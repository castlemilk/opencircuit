//! Board auto-router.
//!
//! [`autoroute_board`] lays copper for every net and returns a [`RoutingReport`]. On a PCB or flex
//! circuit each connection is found by the clearance-aware maze router in [`grid`]: a track, via or
//! stub is only placed where it keeps the design's own gap from every other net's pads, tracks, vias
//! and holes, from keepouts, and from the board edge and slots. A connection that can't be made that
//! way is left open and named in the report; it is never forced through other copper.
//!
//! Prototyping boards are different. On a solderless breadboard every "trace" is an insulated jumper
//! wire, and on perfboard everything above the bottom side is one, so those may cross freely. Only
//! perfboard's soldered bottom tracks are bare copper, and they go through the same router.

mod grid;
mod lead_out;
pub(crate) use lead_out::LONGEST_MM as LONGEST_LEAD_OUT_MM;

use crate::drc::resolve_design_rules_for_circuit;
use crate::model::*;
use crate::pads::{self, PadOwner};
pub(crate) use grid::point_in_polygon;
use grid::{segment_segment_dist, NetTask, Obstacle, Problem, Shape, Style, Terminal, MULT_PREFERRED};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// A pin-to-pin link the netlist asks for that no copper makes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenConnection {
    pub net: String,
    /// `Component.Pin`, or a testpoint id.
    pub from: String,
    pub to: String,
    /// Plain-language cause, when the router knows it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

impl std::fmt::Display for OpenConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {} to {}", self.net, self.from, self.to)?;
        if !self.reason.is_empty() {
            write!(f, " ({})", self.reason)?;
        }
        Ok(())
    }
}

/// Outcome of [`autoroute_board`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RoutingReport {
    /// Pin-to-pin links the netlist needs.
    pub connections: usize,
    /// Links still open. Empty means the board is fully routed.
    pub open: Vec<OpenConnection>,
}

impl RoutingReport {
    pub fn routed(&self) -> usize {
        self.connections - self.open.len()
    }

    pub fn is_complete(&self) -> bool {
        self.open.is_empty()
    }

    /// One line for status bars and logs.
    pub fn summary(&self) -> String {
        if self.is_complete() {
            return format!("all {} connections routed", self.connections);
        }
        let named: Vec<String> = self.open.iter().take(3).map(|o| format!("{} {} to {}", o.net, o.from, o.to)).collect();
        let more = match self.open.len() {
            0..=3 => String::new(),
            n => format!(" and {} more", n - 3),
        };
        format!("{} of {} connections routed; still open: {}{more}", self.routed(), self.connections, named.join(", "))
    }
}

fn is_ground(upper: &str) -> bool {
    upper == "GND" || upper == "0" || upper == "VSS"
}

fn is_power(upper: &str) -> bool {
    upper.starts_with("VCC") || upper.starts_with("VDD") || upper.starts_with("VIN") || upper.ends_with('V')
}

/// Nets the DFM-204 rule and auto-fix hold to the power width, a wider set than [`is_power`].
fn needs_power_width(upper: &str) -> bool {
    is_ground(upper) || is_power(upper) || ["PWR", "5V", "12V", "24V"].iter().any(|s| upper.contains(s))
}

/// Whether a trace on `layer` is an insulated wire rather than bare copper, so that crossing it is harmless.
pub(crate) fn is_jumper_wire(style: BoardStyle, layer: CopperLayer) -> bool {
    match style {
        BoardStyle::Breadboard => true,
        BoardStyle::Perfboard => layer != CopperLayer::Bottom,
        BoardStyle::Pcb | BoardStyle::FlexFpc => false,
    }
}

fn net_rule<'a>(routing: &'a RoutingSpec, net: &str) -> Option<&'a NetRouteRule> {
    routing
        .net_rules
        .get(net)
        .or_else(|| routing.net_rules.iter().find(|(k, _)| k.eq_ignore_ascii_case(net)).map(|(_, v)| v))
}

/// Routes every net of `circuit`, honouring `circuit.routing` net rules, differential pairs, locked
/// nets, explicit traces and vias, `board.layer_stackup` planes, keepouts and `circuit.constraints`.
///
/// Copper of locked nets and explicit traces and vias stays exactly as it is; everything else is
/// replaced. The result depends only on the circuit, never on timing.
pub fn autoroute_board(circuit: &mut Circuit) -> RoutingReport {
    circuit.rebuild_nets_from_pins();
    let hand_routed = keep_authored_copper(circuit);
    let mut reasons: Vec<OpenConnection> = Vec::new();

    if circuit.routing.auto_route {
        match circuit.board.style {
            BoardStyle::Breadboard => lay_jumpers(circuit, &hand_routed, |_| true),
            BoardStyle::Perfboard => {
                // Bare soldered tracks underneath where they fit; an insulated jumper for the rest.
                let bottom: HashSet<String> = route_plans(circuit)
                    .into_iter()
                    .filter(|p| p.layer == CopperLayer::Bottom && !hand_routed.contains(&p.net))
                    .map(|p| p.net)
                    .collect();
                route_copper(circuit, &[CopperLayer::Bottom], |net| bottom.contains(net));
                bridge_open_with_jumpers(circuit, &bottom);
                lay_jumpers(circuit, &hand_routed, |net| !bottom.contains(net));
            }
            BoardStyle::Pcb | BoardStyle::FlexFpc => {
                let layers: &[CopperLayer] = match circuit.board.layer_count {
                    0 | 1 => &[CopperLayer::Top],
                    2 | 3 => &[CopperLayer::Top, CopperLayer::Bottom],
                    _ => &[CopperLayer::Top, CopperLayer::Inner1, CopperLayer::Inner2, CopperLayer::Bottom],
                };
                reasons = route_copper(circuit, layers, |net| !hand_routed.contains(net));
            }
        }
    }
    circuit.revision += 1;

    let mut open = open_connections(circuit);
    for o in open.iter_mut().filter(|o| o.reason.is_empty()) {
        o.reason = if !circuit.routing.auto_route {
            "auto-routing is switched off for this board".into()
        } else if hand_routed.contains(&o.net) {
            "this net is locked or drawn by hand, so the router leaves it alone".into()
        } else {
            let on_net = || reasons.iter().filter(|r| r.net == o.net);
            let at_pin = on_net().find(|r| [&r.from, &r.to].iter().any(|p| **p == o.from || **p == o.to));
            at_pin.or_else(|| on_net().next()).map(|r| r.reason.clone()).unwrap_or_default()
        };
    }
    RoutingReport { connections: connection_count(circuit), open }
}

/// Clears router-made copper and returns the nets whose copper the user owns.
fn keep_authored_copper(circuit: &mut Circuit) -> HashSet<String> {
    let routing = &circuit.routing;
    let locked: HashSet<String> = routing.locked_nets.iter().map(|s| s.to_ascii_uppercase()).collect();
    let is_locked = |net: &str| locked.contains(&net.to_ascii_uppercase());

    circuit.traces.retain(|t| is_locked(&t.net_name));
    circuit.vias.retain(|v| is_locked(&v.net_name));
    for et in routing.explicit_traces.iter().filter(|et| et.points.len() >= 2) {
        let trace = TraceSegment {
            net_name: et.net.clone(),
            layer: et.layer,
            width_mm: et.width_mm.clamp(0.12, 6.0),
            points_mm: et.points.iter().map(|&[x, y]| Vec2::new(x, y)).collect(),
        };
        // A net can be both locked and explicit; don't stack a second copy on every re-route.
        if !circuit.traces.contains(&trace) {
            circuit.traces.push(trace);
        }
    }
    for v in &routing.explicit_vias {
        if !circuit.vias.contains(v) {
            circuit.vias.push(v.clone());
        }
    }
    circuit.traces.iter().map(|t| t.net_name.clone()).collect()
}

// ---------------------------------------------------------------------------------------------
// What each net asks for
// ---------------------------------------------------------------------------------------------

/// Resolved routing intent of one net.
struct NetPlan {
    net: String,
    layer: CopperLayer,
    /// The layer was asked for (net rule, differential pair or plane), not just the default.
    layer_declared: bool,
    width: f64,
    width_declared: bool,
    clearance: Option<f64>,
    heavy: bool,
    pair: Option<usize>,
    stitch: bool,
}

fn route_plans(circuit: &Circuit) -> Vec<NetPlan> {
    let routing = &circuit.routing;
    let plane_layer: BTreeMap<String, CopperLayer> = circuit
        .board
        .layer_stackup
        .iter()
        .filter_map(|ls| ls.net.as_ref().map(|n| (n.trim().to_ascii_uppercase(), ls.name)))
        .filter(|(n, _)| !n.is_empty())
        .collect();
    net_names(circuit)
        .into_iter()
        .map(|net| {
            let upper = net.to_ascii_uppercase();
            let rule = net_rule(routing, &net);
            let pair = routing
                .diff_pairs
                .iter()
                .position(|dp| dp.pos.eq_ignore_ascii_case(&net) || dp.neg.eq_ignore_ascii_case(&net));
            let heavy = is_ground(&upper) || is_power(&upper);
            let declared_width = rule
                .and_then(|r| r.width_mm)
                .map(|w| w.clamp(0.12, 6.0))
                .or_else(|| pair.map(|i| routing.diff_pairs[i].width_mm.clamp(0.12, 3.0)));
            let declared_layer = rule
                .and_then(|r| r.layer)
                .or_else(|| pair.map(|i| routing.diff_pairs[i].layer))
                .or_else(|| plane_layer.get(&upper).copied());
            NetPlan {
                layer: declared_layer.unwrap_or(if is_ground(&upper) { CopperLayer::Bottom } else { CopperLayer::Top }),
                layer_declared: declared_layer.is_some(),
                width: declared_width.unwrap_or(if heavy {
                    routing.default_power_width_mm.clamp(0.2, 6.0)
                } else {
                    routing.default_signal_width_mm.clamp(0.12, 4.0)
                }),
                width_declared: declared_width.is_some(),
                clearance: rule.and_then(|r| r.clearance_mm).map(|c| c.clamp(0.05, 3.0)),
                heavy,
                pair,
                stitch: rule.is_some_and(|r| r.via_stitch),
                net,
            }
        })
        .collect()
}

/// Every place a net must reach: component pins, connector pins, testpoints and explicit vias.
struct Pad {
    net: String,
    label: String,
    pos: Vec2,
    /// Half its narrower side.
    radius: f64,
    shape: Shape,
    /// Pad the part joins this one to inside, so no track has to.
    joined_inside: Option<String>,
    /// `None` = every layer.
    layer: Option<CopperLayer>,
    ways_out: Vec<Vec2>,
    /// The large pad under a chip, which vias may go through to the ground plane.
    takes_vias: bool,
}

fn board_pads(circuit: &Circuit) -> Vec<Pad> {
    // Leads go through a prototyping board whatever the package.
    let all_through = matches!(circuit.board.style, BoardStyle::Perfboard | BoardStyle::Breadboard);
    pads::board_pads(circuit)
        .into_iter()
        .filter(|p| p.owner != PadOwner::MountingHole)
        .map(|p| Pad {
            layer: match p.owner {
                PadOwner::Testpoint => Some(p.layers[0]),
                _ if p.drill_mm.is_some() || all_through => None,
                _ => Some(p.layers[0]),
            },
            radius: p.narrow_mm() * 0.5,
            shape: {
                let copper = p.copper();
                match copper.core[..] {
                    [a, b] => Shape::Track { a, b, r: copper.radius },
                    [a, b, c, d] => Shape::Pad { core: [a, b, c, d], r: copper.radius },
                    _ => Shape::Disc { c: p.position_mm, r: copper.radius },
                }
            },
            takes_vias: p.paste_windows != (1, 1),
            ways_out: ways_out(circuit, &p),
            joined_inside: p.joined_inside,
            net: p.net,
            label: p.label,
            pos: p.position_mm,
        })
        .collect()
}

/// From the centre of a part's pad to the middle of the sides a lead-out may leave by: the ends of a long pad,
/// or any side of a square one, the one facing away from the part first.
fn ways_out(circuit: &Circuit, p: &pads::BoardPad) -> Vec<Vec2> {
    let owner = circuit.components.iter().find(|c| p.label.strip_prefix(c.id.as_str()).is_some_and(|rest| rest.starts_with(['.', ' '])));
    let Some(part) = owner.filter(|_| p.owner == PadOwner::Component && p.drill_mm.is_none()) else { return Vec::new() };
    let (w, h) = (p.size_mm.x * 0.5, p.size_mm.y * 0.5);
    let mut ways: Vec<Vec2> = [(w, 0.0), (0.0, h)]
        .into_iter()
        .filter(|(x, y)| x + y > 0.8 * w.max(h))
        .flat_map(|(x, y)| [Vec2::new(x, y), Vec2::new(-x, -y)])
        .map(|v| v.rotate_deg(p.rotation_deg))
        .collect();
    let away = |v: &Vec2| v.x * (p.position_mm.x - part.position_mm.x) + v.y * (p.position_mm.y - part.position_mm.y);
    ways.sort_by(|a, b| away(b).total_cmp(&away(a)));
    ways
}

/// Nets with something to join, in name order. `circuit.nets` leaves out nets that only connectors use.
fn net_names(circuit: &Circuit) -> BTreeSet<String> {
    let connector_nets = circuit.connectors.iter().flat_map(|c| &c.pins).map(|p| p.net.trim()).filter(|n| !n.is_empty());
    circuit.nets.iter().map(|n| n.name.as_str()).chain(connector_nets).map(String::from).collect()
}

/// Pins of connectors that no file has pads for, so nothing can be routed to them: label, net and cause.
fn padless_pins(circuit: &Circuit) -> Vec<(String, String, String)> {
    circuit
        .connectors
        .iter()
        .filter_map(|c| Some((c, pads::connector_without_pads(c)?)))
        .flat_map(|(c, why)| {
            let why = why.trim_end_matches('.').to_string();
            c.pins.iter().map(move |p| (format!("{}.{}", c.id, p.pin), p.net.trim().to_string(), why.clone()))
        })
        .filter(|(_, net, _)| !net.is_empty())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Bare copper
// ---------------------------------------------------------------------------------------------

/// Routes the nets `wanted` picks on `layers`, appending to `circuit.traces` and `circuit.vias`.
/// Returns the links it had to leave open, and why.
fn route_copper(circuit: &mut Circuit, layers: &[CopperLayer], wanted: impl Fn(&str) -> bool) -> Vec<OpenConnection> {
    let rules = resolve_design_rules_for_circuit(circuit);
    let board = &circuit.board;
    let base_gap = rules.min_clearance_mm.max(0.05);
    let layer_bit = |l: CopperLayer| layers.iter().position(|&x| x == l).map_or(0u8, |i| 1 << i);
    let all_layers: u8 = (1 << layers.len()) - 1;
    let gap_of = |net: &str| net_rule(&circuit.routing, net).and_then(|r| r.clearance_mm).unwrap_or(0.0).max(base_gap);

    let pads = board_pads(circuit);
    let mut plans: Vec<(NetPlan, Vec<Terminal>, f64)> = route_plans(circuit)
        .into_iter()
        .filter(|p| wanted(&p.net))
        .map(|p| {
            let mut terminals: Vec<Terminal> = pads
                .iter()
                .filter(|pad| pad.net == p.net && pad.joined_inside.is_none())
                .map(|pad| Terminal {
                    label: pad.label.clone(),
                    pos: pad.pos,
                    radius: pad.radius,
                    layers: pad.layer.map_or(all_layers, layer_bit),
                    ways_out: pad.ways_out.clone(),
                })
                .filter(|t| t.layers != 0)
                .collect();
            for (i, v) in circuit.vias.iter().filter(|v| v.net_name == p.net).enumerate() {
                // A stitching via that already lands in the net's own pour needs no track.
                if !in_own_pour(circuit, &p.net, v.position_mm) {
                    terminals.push(Terminal {
                        label: format!("via {}", i + 1),
                        pos: v.position_mm,
                        radius: v.outer_diameter_mm * 0.5,
                        layers: all_layers,
                        ways_out: Vec::new(),
                    });
                }
            }
            let mut reach = 0.0f64;
            for t in &terminals {
                reach = reach.max(t.pos.dist(terminals[0].pos));
            }
            (p, terminals, reach)
        })
        .filter(|(_, t, _)| t.len() >= 2)
        .collect();
    // Pairs first, then short signals, long signals, supplies and finally ground and plane nets,
    // which have the most freedom to go round.
    plans.sort_by(|(a, _, ra), (b, _, rb)| {
        let rank = |p: &NetPlan| {
            let ground = is_ground(&p.net.to_ascii_uppercase());
            (if p.pair.is_some() { 0 } else if !p.heavy { 1 } else if !ground { 2 } else { 3 }, p.pair)
        };
        rank(a).cmp(&rank(b)).then(ra.total_cmp(rb)).then(a.net.cmp(&b.net))
    });
    let index: HashMap<String, usize> = plans.iter().enumerate().map(|(i, (p, _, _))| (p.net.clone(), i)).collect();

    let mut obstacles: Vec<Obstacle> = Vec::new();
    for pad in &pads {
        obstacles.push(Obstacle {
            label: pad.label.clone(),
            shape: pad.shape,
            layers: pad.layer.map_or(all_layers, layer_bit),
            net: index.get(&pad.net).copied(),
            clearance: gap_of(&pad.net),
            no_via: !pad.takes_vias,
        });
    }
    for t in &circuit.traces {
        for s in t.points_mm.windows(2) {
            obstacles.push(Obstacle {
                label: format!("the fixed {} track", t.net_name),
                shape: Shape::Track { a: s[0], b: s[1], r: t.width_mm * 0.5 },
                layers: layer_bit(t.layer),
                net: index.get(&t.net_name).copied(),
                clearance: gap_of(&t.net_name),
                no_via: false,
            });
        }
    }
    for v in &circuit.vias {
        obstacles.push(Obstacle {
            label: format!("the fixed {} via", v.net_name),
            shape: Shape::Disc { c: v.position_mm, r: v.outer_diameter_mm * 0.5 },
            layers: all_layers,
            net: index.get(&v.net_name).copied(),
            clearance: gap_of(&v.net_name),
            no_via: true,
        });
    }
    for hole in pads::mounting_holes(board) {
        obstacles.push(Obstacle {
            label: "a mounting hole".into(),
            shape: Shape::Disc { c: hole.position_mm, r: hole.keepout_mm * 0.5 },
            layers: all_layers,
            net: None,
            clearance: base_gap.max(0.25),
            no_via: true,
        });
    }
    if circuit.routing.avoid_keepouts {
        for k in board.keepouts.iter().filter(|k| matches!(k.kind, KeepoutKind::RfAntenna | KeepoutKind::CopperKeepout)) {
            let (hx, hy) = (k.width_mm * 0.5, k.height_mm * 0.5);
            obstacles.push(Obstacle {
                label: format!("keepout {}", if k.label.is_empty() { &k.id } else { &k.label }),
                shape: Shape::Rect {
                    min: Vec2::new(k.center_mm.x - hx, k.center_mm.y - hy),
                    max: Vec2::new(k.center_mm.x + hx, k.center_mm.y + hy),
                },
                layers: all_layers,
                net: None,
                clearance: base_gap,
                no_via: true,
            });
        }
    }

    let min_drill = rules.min_via_drill_mm.max(0.1);
    let min_ring = rules.min_annular_ring_mm.max(0.05);
    let nets: Vec<NetTask> = plans
        .iter()
        .map(|(p, terminals, _)| {
            let rule_floor = if needs_power_width(&p.net.to_ascii_uppercase()) {
                rules.min_trace_width_mm.max(rules.power_net_min_width_mm)
            } else {
                rules.min_trace_width_mm
            };
            let (width, floor) = if p.width_declared {
                (p.width.max(rules.min_trace_width_mm), p.width.max(rules.min_trace_width_mm))
            } else {
                (p.width.max(rule_floor), rule_floor.max(0.2).min(p.width.max(rule_floor)))
            };
            let (outer, drill) = if p.heavy { (1.2, 0.6) } else { (0.8, 0.4) };
            let drill = f64::max(drill, min_drill);
            let clearance = p.clearance.unwrap_or(0.0).max(base_gap);
            let preferred = Style { width, clearance, via_outer: f64::max(outer, drill + 2.0 * min_ring), via_drill: drill };
            let small_drill = min_drill.max(0.3).min(drill);
            let tight = Style {
                width: floor,
                clearance,
                via_outer: (small_drill + 2.0 * min_ring.max(0.15)).min(preferred.via_outer),
                via_drill: small_drill,
            };
            NetTask {
                terminals: terminals.clone(),
                styles: if tight == preferred { vec![preferred] } else { vec![preferred, tight] },
                may_neck: !p.width_declared,
                min_width: floor,
                least_width: rules.min_trace_width_mm.max(0.1),
                layer_mult: layer_costs(circuit, p, layers),
                stitch: p.stitch,
            }
        })
        .collect();

    let mut problem = Problem {
        half_w: board.width_mm * 0.5,
        half_h: board.height_mm * 0.5,
        outline: if board.outline.len() >= 3 { board.outline.iter().map(|&[x, y]| Vec2::new(x, y)).collect() } else { Vec::new() },
        cutouts: board
            .cutouts
            .iter()
            .map(|c| {
                let (hx, hy) = (c.width_mm * 0.5, c.height_mm * 0.5);
                (Vec2::new(c.center_mm.x - hx, c.center_mm.y - hy), Vec2::new(c.center_mm.x + hx, c.center_mm.y + hy))
            })
            .collect(),
        edge_clearance: rules.min_edge_clearance_mm.max(0.0),
        layer_count: layers.len(),
        obstacles,
        nets,
        manhattan: circuit.routing.strategy == RouteStrategy::Manhattan,
        budget: 6_000_000,
    };
    let solution = grid::solve(&mut problem);

    for t in solution.tracks {
        circuit.traces.push(TraceSegment {
            net_name: plans[t.net].0.net.clone(),
            layer: layers[t.layer],
            width_mm: t.width,
            points_mm: t.points,
        });
    }
    for v in solution.vias {
        circuit.vias.push(Via {
            net_name: plans[v.net].0.net.clone(),
            position_mm: v.pos,
            outer_diameter_mm: v.outer,
            drill_diameter_mm: v.drill,
        });
    }
    solution
        .failures
        .into_iter()
        .map(|f| {
            let (plan, terminals, _) = &plans[f.net];
            OpenConnection {
                net: plan.net.clone(),
                from: terminals[f.from].label.clone(),
                to: terminals[f.to].label.clone(),
                reason: f.reason,
            }
        })
        .collect()
}

/// How willingly a net uses each layer, relative to [`MULT_PREFERRED`] on the one it should be on.
fn layer_costs(circuit: &Circuit, plan: &NetPlan, layers: &[CopperLayer]) -> [u32; grid::MAX_LAYERS] {
    let board = &circuit.board;
    let mut out = [MULT_PREFERRED; grid::MAX_LAYERS];
    if !layers.contains(&plan.layer) {
        return out;
    }
    for (i, &l) in layers.iter().enumerate() {
        if l == plan.layer {
            continue;
        }
        let someone_elses_plane = board.layer_stackup.iter().any(|s| {
            s.name == l
                && (matches!(s.role, LayerRole::GroundPlane | LayerRole::PowerPlane)
                    || s.net.as_ref().is_some_and(|n| !n.trim().is_empty()))
        });
        let inner = matches!(l, CopperLayer::Inner1 | CopperLayer::Inner2);
        out[i] = if someone_elses_plane {
            24 // slicing a plane is a last resort, though still better than an open net
        } else if board.zones.iter().any(|z| z.layer == l && !z.net.eq_ignore_ascii_case(&plan.net)) {
            10
        } else if plan.layer_declared {
            12
        } else if inner {
            10
        } else if plan.layer == CopperLayer::Bottom {
            6
        } else {
            5
        };
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Insulated jumper wires (breadboard, and the top side of perfboard)
// ---------------------------------------------------------------------------------------------

fn lay_jumpers(circuit: &mut Circuit, hand_routed: &HashSet<String>, wanted: impl Fn(&str) -> bool) {
    let pads = board_pads(circuit);
    for (i, plan) in route_plans(circuit).into_iter().enumerate() {
        let points: Vec<Vec2> = pads.iter().filter(|p| p.net == plan.net && p.joined_inside.is_none()).map(|p| p.pos).collect();
        if points.len() < 2 || hand_routed.contains(&plan.net) || !wanted(&plan.net) {
            continue;
        }
        let mut joined = vec![false; points.len()];
        joined[0] = true;
        for _ in 1..points.len() {
            let mut best = (f64::INFINITY, 0, 0);
            for u in (0..points.len()).filter(|&u| joined[u]) {
                for v in (0..points.len()).filter(|&v| !joined[v]) {
                    let d = points[u].dist(points[v]);
                    if d < best.0 {
                        best = (d, u, v);
                    }
                }
            }
            joined[best.2] = true;
            push_jumper(circuit, &plan, i, points[best.1], points[best.2], plan.layer);
        }
    }
}

/// Finishes nets the bottom side had no room for with a wire on top.
fn bridge_open_with_jumpers(circuit: &mut Circuit, nets: &HashSet<String>) {
    let at: HashMap<String, Vec2> = board_pads(circuit).into_iter().map(|p| (p.label, p.pos)).collect();
    let plans = route_plans(circuit);
    for o in open_connections(circuit).into_iter().filter(|o| nets.contains(&o.net)) {
        let (Some(&a), Some(&b)) = (at.get(&o.from), at.get(&o.to)) else { continue };
        if let Some((i, plan)) = plans.iter().enumerate().find(|(_, p)| p.net == o.net) {
            push_jumper(circuit, plan, i, a, b, CopperLayer::Top);
        }
    }
}

fn push_jumper(circuit: &mut Circuit, plan: &NetPlan, lane: usize, a: Vec2, b: Vec2, layer: CopperLayer) {
    let pad = plan.width * 0.5 + plan.clearance.unwrap_or(0.55).clamp(0.15, 3.0);
    let boxes: Vec<(f64, f64, f64, f64)> = circuit
        .board
        .keepouts
        .iter()
        .filter(|k| circuit.routing.avoid_keepouts && matches!(k.kind, KeepoutKind::RfAntenna | KeepoutKind::CopperKeepout))
        .map(|k| {
            let (hx, hy) = (k.width_mm * 0.5 + pad, k.height_mm * 0.5 + pad);
            (k.center_mm.x - hx, k.center_mm.x + hx, k.center_mm.y - hy, k.center_mm.y + hy)
        })
        .collect();
    let square = vec![a, Vec2::new(b.x, a.y), b];
    let points_mm = if circuit.routing.strategy == RouteStrategy::Manhattan && first_hit_box(&square, &boxes).is_none() {
        square
    } else {
        // Fan parallel wires out a little so the flat views stay readable.
        let offset = ((lane % 5) as f64 - 2.0) * 0.65;
        let half_w = (circuit.board.width_mm * 0.5 - 1.5).max(8.0);
        let half_h = (circuit.board.height_mm * 0.5 - 1.5).max(8.0);
        route_octilinear_keepout_aware(a, b, offset, &boxes, half_w, half_h)
    };
    circuit.traces.push(TraceSegment { net_name: plan.net.clone(), layer, width_mm: plan.width, points_mm });
}

// ---------------------------------------------------------------------------------------------
// Connectivity of whatever copper is on the board
// ---------------------------------------------------------------------------------------------

fn in_zone(z: &CopperZone, p: Vec2) -> bool {
    let poly: Vec<Vec2> = z.outline.iter().map(|&[x, y]| Vec2::new(x, y)).collect();
    poly.len() >= 3 && point_in_polygon(p, &poly)
}

/// Whether `p` lies in a pour that belongs to `net`, on any layer.
fn in_own_pour(circuit: &Circuit, net: &str, p: Vec2) -> bool {
    circuit.board.zones.iter().any(|z| z.net.eq_ignore_ascii_case(net) && in_zone(z, p))
        || (circuit.board.gnd_copper_pour && is_ground(&net.to_ascii_uppercase()))
}

fn connection_count(circuit: &Circuit) -> usize {
    let mut pins: BTreeMap<String, usize> = BTreeMap::new();
    let known = net_names(circuit);
    let padless = padless_pins(circuit).into_iter().map(|(_, net, _)| net);
    for net in board_pads(circuit).into_iter().filter(|p| p.joined_inside.is_none()).map(|p| p.net).chain(padless).filter(|n| known.contains(n)) {
        *pins.entry(net).or_default() += 1;
    }
    pins.values().map(|n| n - 1).sum()
}

/// Links the netlist asks for that the copper on the board doesn't make, whoever drew that copper.
///
/// Works from geometry alone, so it is equally true of imported and hand-edited boards. A pour is
/// taken to join what it covers on its own net.
pub fn open_connections(circuit: &Circuit) -> Vec<OpenConnection> {
    struct Item {
        shape: Shape,
        layer: Option<CopperLayer>,
    }
    let ends = |s: &Shape| match *s {
        Shape::Disc { c, .. } => (c, c),
        Shape::Track { a, b, .. } => (a, b),
        Shape::Rect { min, max } => (min, max),
        Shape::Pad { core, .. } => {
            let middle = Vec2::new((core[0].x + core[2].x) * 0.5, (core[0].y + core[2].y) * 0.5);
            (middle, middle)
        }
    };
    let gap = |a: &Shape, b: &Shape| {
        let ((a0, a1), (b0, b1)) = (ends(a), ends(b));
        match (a, b) {
            (Shape::Pad { core, .. }, Shape::Pad { core: other, .. }) => {
                (0..4).map(|i| grid::core_dist(core, other[i], other[(i + 1) % 4])).fold(grid::core_dist(other, core[0], core[0]), f64::min)
            }
            (Shape::Pad { core, .. }, _) => grid::core_dist(core, b0, b1),
            (_, Shape::Pad { core, .. }) => grid::core_dist(core, a0, a1),
            _ => segment_segment_dist(a0, a1, b0, b1),
        }
    };
    let mut by_net: BTreeMap<&str, (Vec<&Pad>, Vec<Item>, Vec<(usize, usize)>)> = BTreeMap::new();
    let pads = board_pads(circuit);
    let names = net_names(circuit);
    for n in &names {
        by_net.insert(n, Default::default());
    }
    for p in &pads {
        if let Some(e) = by_net.get_mut(p.net.as_str()).filter(|_| p.joined_inside.is_none()) {
            e.0.push(p);
        }
    }
    for e in by_net.values_mut() {
        let own: Vec<Item> = e.0.iter().map(|p| Item { shape: p.shape, layer: p.layer }).collect();
        e.1.extend(own);
    }
    for p in &pads {
        let (Some(first), Some(e)) = (&p.joined_inside, by_net.get_mut(p.net.as_str())) else { continue };
        if let Some(i) = e.0.iter().position(|o| o.label == *first) {
            e.2.push((i, e.1.len()));
            e.1.push(Item { shape: p.shape, layer: p.layer });
        }
    }
    for t in &circuit.traces {
        let Some(e) = by_net.get_mut(t.net_name.as_str()) else { continue };
        let first = e.1.len();
        if is_jumper_wire(circuit.board.style, t.layer) {
            // Only the two bared ends make contact.
            if let (Some(&a), Some(&b)) = (t.points_mm.first(), t.points_mm.last()) {
                e.1.push(Item { shape: Shape::Disc { c: a, r: 0.05 }, layer: None });
                e.1.push(Item { shape: Shape::Disc { c: b, r: 0.05 }, layer: None });
                e.2.push((first, first + 1));
            }
            continue;
        }
        for (k, s) in t.points_mm.windows(2).enumerate() {
            e.1.push(Item { shape: Shape::Track { a: s[0], b: s[1], r: t.width_mm * 0.5 }, layer: Some(t.layer) });
            if k > 0 {
                e.2.push((first + k - 1, first + k));
            }
        }
    }
    for v in &circuit.vias {
        if let Some(e) = by_net.get_mut(v.net_name.as_str()) {
            e.1.push(Item { shape: Shape::Disc { c: v.position_mm, r: v.outer_diameter_mm * 0.5 }, layer: None });
        }
    }

    let mut open = Vec::new();
    for (net, (pins, items, tied)) in &by_net {
        if pins.len() < 2 {
            continue;
        }
        let zones: Vec<&CopperZone> = circuit.board.zones.iter().filter(|z| z.net.eq_ignore_ascii_case(net)).collect();
        let poured = circuit.board.gnd_copper_pour && is_ground(&net.to_ascii_uppercase());
        let mut parent: Vec<usize> = (0..items.len() + zones.len() + 1).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        let mut join = |a: usize, b: usize| {
            let (a, b) = (find(&mut parent, a), find(&mut parent, b));
            parent[a.max(b)] = a.min(b);
        };
        for &(a, b) in tied {
            join(a, b);
        }
        for (i, a) in items.iter().enumerate() {
            let (a0, a1) = ends(&a.shape);
            for (j, b) in items.iter().enumerate().skip(i + 1) {
                if matches!((a.layer, b.layer), (Some(x), Some(y)) if x != y) {
                    continue;
                }
                let (b0, b1) = ends(&b.shape);
                let reach = a.shape.radius() + b.shape.radius();
                // A pad is looked up by its middle here, so allow for its corners.
                let corners = |s: &Shape| if let Shape::Pad { core, .. } = s { core[0].dist(core[2]) * 0.5 } else { 0.0 };
                let span = reach + corners(&a.shape) + corners(&b.shape);
                let apart = |p: f64, q: f64, r: f64, s: f64| p.min(q) - r.max(s) > span || r.min(s) - p.max(q) > span;
                if apart(a0.x, a1.x, b0.x, b1.x) || apart(a0.y, a1.y, b0.y, b1.y) {
                    continue;
                }
                if gap(&a.shape, &b.shape) < reach - 1e-6 {
                    join(i, j);
                }
            }
            for (z, zone) in zones.iter().enumerate() {
                if a.layer.map_or(true, |l| l == zone.layer) && (in_zone(zone, a0) || in_zone(zone, a1)) {
                    join(i, items.len() + z);
                }
            }
            if poured && a.layer.map_or(true, |l| l == CopperLayer::Bottom) {
                join(i, items.len() + zones.len());
            }
        }
        // Name one link per missing join, between the closest pins either side of the gap.
        loop {
            let root: Vec<usize> = (0..pins.len()).map(|i| find(&mut parent, i)).collect();
            let mut best: Option<(f64, usize, usize)> = None;
            for i in 0..pins.len() {
                for j in i + 1..pins.len() {
                    let d = pins[i].pos.dist(pins[j].pos);
                    if root[i] != root[j] && best.map_or(true, |b| d < b.0) {
                        best = Some((d, i, j));
                    }
                }
            }
            let Some((_, i, j)) = best else { break };
            open.push(OpenConnection {
                net: net.to_string(),
                from: pins[i].label.clone(),
                to: pins[j].label.clone(),
                reason: String::new(),
            });
            let (a, b) = (root[i].min(root[j]), root[i].max(root[j]));
            parent[b] = a;
        }
    }
    let mut anchor: BTreeMap<String, String> = BTreeMap::new();
    for p in pads {
        anchor.entry(p.net).or_insert(p.label);
    }
    for (to, net, reason) in padless_pins(circuit) {
        match anchor.get(&net) {
            Some(from) => open.push(OpenConnection { net, from: from.clone(), to, reason }),
            None => drop(anchor.insert(net, to)),
        }
    }
    open.sort_by(|a, b| a.net.cmp(&b.net));
    open
}

fn segment_hits_aabb(a: Vec2, b: Vec2, min_x: f64, max_x: f64, min_y: f64, max_y: f64) -> bool {
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    for &(p, q) in &[
        (-dx, a.x - min_x),
        (dx, max_x - a.x),
        (-dy, a.y - min_y),
        (dy, max_y - a.y),
    ] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return false;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    t0 <= t1
}

fn first_hit_box(pts: &[Vec2], boxes: &[(f64, f64, f64, f64)]) -> Option<(f64, f64, f64, f64)> {
    for seg in pts.windows(2) {
        for &b in boxes {
            if segment_hits_aabb(seg[0], seg[1], b.0, b.1, b.2, b.3) {
                return Some(b);
            }
        }
    }
    None
}

fn polyline_len(pts: &[Vec2]) -> f64 {
    pts.windows(2).map(|w| w[0].dist(w[1])).sum()
}

fn route_octilinear_keepout_aware(
    a: Vec2,
    b: Vec2,
    lane_offset: f64,
    boxes: &[(f64, f64, f64, f64)],
    half_bw: f64,
    half_bh: f64,
) -> Vec<Vec2> {
    let default_poly = route_octilinear(a, b, lane_offset);
    if boxes.is_empty() {
        return default_poly;
    }
    let Some(hit) = first_hit_box(&default_poly, boxes) else {
        return default_poly;
    };

    let mut candidates: Vec<Vec<Vec2>> = Vec::with_capacity(10);
    // Clean single-elbow L alternatives
    candidates.push(vec![a, Vec2::new(b.x, a.y), b]);
    candidates.push(vec![a, Vec2::new(a.x, b.y), b]);

    // 4-sided U/Z detours around the obstructing keepout zone with 0.85mm clearance
    let (min_x, max_x, min_y, max_y) = hit;
    let margin = 0.85;
    let y_bot = (min_y - margin).clamp(-half_bh, half_bh);
    let y_top = (max_y + margin).clamp(-half_bh, half_bh);
    let x_left = (min_x - margin).clamp(-half_bw, half_bw);
    let x_right = (max_x + margin).clamp(-half_bw, half_bw);

    candidates.push(vec![a, Vec2::new(a.x, y_bot), Vec2::new(b.x, y_bot), b]);
    candidates.push(vec![a, Vec2::new(a.x, y_top), Vec2::new(b.x, y_top), b]);
    candidates.push(vec![a, Vec2::new(x_left, a.y), Vec2::new(x_left, b.y), b]);
    candidates.push(vec![a, Vec2::new(x_right, a.y), Vec2::new(x_right, b.y), b]);
    // Corner-wrap detours for endpoints tucked beside the keepout edge
    candidates.push(vec![a, Vec2::new(x_left, a.y), Vec2::new(x_left, y_top), Vec2::new(b.x, y_top), b]);
    candidates.push(vec![a, Vec2::new(x_left, a.y), Vec2::new(x_left, y_bot), Vec2::new(b.x, y_bot), b]);
    candidates.push(vec![a, Vec2::new(x_right, a.y), Vec2::new(x_right, y_top), Vec2::new(b.x, y_top), b]);
    candidates.push(vec![a, Vec2::new(x_right, a.y), Vec2::new(x_right, y_bot), Vec2::new(b.x, y_bot), b]);

    let mut best_clean: Option<(f64, Vec<Vec2>)> = None;
    for cand in candidates {
        if first_hit_box(&cand, boxes).is_none() {
            let len = polyline_len(&cand);
            if best_clean.as_ref().map_or(true, |(bl, _)| len < *bl) {
                best_clean = Some((len, cand));
            }
        }
    }

    best_clean.map(|(_, p)| p).unwrap_or(default_poly)
}

/// Builds a clean 45-degree chamfered PCB trace path between `a` and `b`.
fn route_octilinear(a: Vec2, b: Vec2, lane_offset: f64) -> Vec<Vec2> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    if dx.abs() < 0.25 || dy.abs() < 0.25 {
        return vec![a, b];
    }

    let diag = dx.abs().min(dy.abs()).min(3.5);
    let sx = dx.signum();
    let sy = dy.signum();

    if dx.abs() >= dy.abs() {
        let mid_x = a.x + dx * 0.5 + lane_offset;
        let corner1 = Vec2::new(mid_x - sx * diag * 0.5, a.y);
        let corner2 = Vec2::new(mid_x + sx * diag * 0.5, b.y);
        // If chamfer overshoots, fall back to crisp single-45° elbow
        if (corner1.x - a.x) * sx < 0.0 || (b.x - corner2.x) * sx < 0.0 {
            let elbow = Vec2::new(b.x - sx * diag, a.y);
            vec![a, elbow, Vec2::new(b.x, a.y + sy * diag), b]
        } else {
            vec![a, corner1, corner2, b]
        }
    } else {
        let mid_y = a.y + dy * 0.5 + lane_offset;
        let corner1 = Vec2::new(a.x, mid_y - sy * diag * 0.5);
        let corner2 = Vec2::new(b.x, mid_y + sy * diag * 0.5);
        if (corner1.y - a.y) * sy < 0.0 || (b.y - corner2.y) * sy < 0.0 {
            let elbow = Vec2::new(a.x, b.y - sy * diag);
            vec![a, elbow, Vec2::new(a.x + sx * diag, b.y), b]
        } else {
            vec![a, corner1, corner2, b]
        }
    }
}

#[cfg(test)]
mod keepout_route_tests {
    use super::*;

    #[test]
    fn keepout_aware_autorouter_detours_traces_with_zero_drc_301() {
        let mut circuit = crate::presets::load_preset("mosfet_led_driver").unwrap();
        let bw = circuit.board.width_mm;
        let bh = circuit.board.height_mm;
        circuit.board.add_corner_mounting_holes("M3");
        circuit.board.keepouts.push(KeepoutZone {
            id: "KO1".into(),
            label: "2.4GHz RF Antenna".into(),
            kind: KeepoutKind::RfAntenna,
            center_mm: Vec2::new(bw * 0.5 - 12.0, -bh * 0.5 + 8.5),
            width_mm: 17.0,
            height_mm: 11.0,
        });
        circuit.board.keepouts.push(KeepoutZone {
            id: "KO2".into(),
            label: "HV Copper Keepout".into(),
            kind: KeepoutKind::CopperKeepout,
            center_mm: Vec2::new(-bw * 0.5 + 13.0, bh * 0.5 - 9.5),
            width_mm: 15.0,
            height_mm: 10.0,
        });

        let rules = crate::drc::DesignRules::default();
        let fix = crate::drc::auto_fix_drc_with_rules(&mut circuit, None, &rules);
        let drc301: Vec<_> = fix
            .report_after
            .violations
            .iter()
            .filter(|v| v.code == "DRC-301")
            .collect();
        assert!(
            drc301.is_empty(),
            "expected keepout-aware autorouter + auto-fix to yield 0 DRC-301 errors, got: {drc301:#?}"
        );
    }

    #[test]
    fn locked_nets_preserve_manual_copper_verbatim_across_autoroute() {
        let mut circuit = crate::presets::load_preset("mosfet_led_driver").unwrap();
        let target_net = circuit.traces[0].net_name.clone();
        let manual_pts = vec![
            Vec2::new(-18.5, -12.25),
            Vec2::new(0.0, -12.25),
            Vec2::new(14.75, 4.5),
        ];
        circuit.traces.retain(|t| t.net_name != target_net);
        circuit.traces.push(TraceSegment {
            net_name: target_net.clone(),
            layer: CopperLayer::Inner2,
            width_mm: 1.35,
            points_mm: manual_pts.clone(),
        });
        circuit.routing.locked_nets.push(target_net.clone());

        autoroute_board(&mut circuit);

        let preserved: Vec<&TraceSegment> = circuit
            .traces
            .iter()
            .filter(|t| t.net_name == target_net)
            .collect();
        assert_eq!(preserved.len(), 1);
        assert_eq!(preserved[0].layer, CopperLayer::Inner2);
        assert!((preserved[0].width_mm - 1.35).abs() < 1e-6);
        assert_eq!(preserved[0].points_mm, manual_pts);
    }
}
