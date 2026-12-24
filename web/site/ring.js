// The footer: tracks run round an eight-sided ring that never quite closes. Light runs along them, and now and then
// it jumps the gap. Point at "Open the studio" and the ring closes.
import { gl1, whileSeen } from "./gl.js";

const HEAD = `precision highp float;uniform vec2 S;uniform float T,K,close;
float hash(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float fade(float y){return smoothstep(.0,.16,y)*(1.-smoothstep(.9,1.,y));}`;
const CAM = `attribute vec3 p;attribute vec2 d;attribute vec4 q;uniform vec2 S;uniform vec4 cam;uniform vec2 mid;uniform float rot,T,close;varying vec4 vq;varying vec3 vw;varying float vy;
vec3 view(vec3 w){float c=cos(rot),s=sin(rot);w.xz=vec2(c*w.x-s*w.z,s*w.x+c*w.z);w.z+=cam.w;w.y-=cam.x;return vec3(w.x,w.y*cam.z+w.z*cam.y,w.z*cam.z-w.y*cam.y);}
vec2 scr(vec3 c,float f){return mid+vec2(c.x,-c.y)*f/max(c.z,.2);}`;
// ribbons: p = x, z on the plane and side; d = direction; q = half width, distance along, phase, brightness
const RV = CAM + `uniform float focal;void main(){vec3 w=vec3(p.x,q.y<-1.?.02:0.,p.y);vec3 c=view(w);vec2 a=scr(c,focal),b=scr(view(vec3(p.x+d.x*.06,w.y,p.y+d.y*.06)),focal)-a;float l=length(b);vec2 n=l>1e-5?vec2(-b.y,b.x)/l:vec2(0.,1.);
 float h=q.x*focal/max(c.z,.2),f=min(1.,h/.55+.2);h=max(h,.55);float o=p.z*(h*3.+5.);vq=vec4(o,h,q.y,q.z);vw=vec3(length(p.xy),q.w*f,c.z);a+=n*o;vy=a.y/S.y;gl_Position=c.z<.25?vec4(2.,2.,0.,1.):vec4(a.x/S.x*2.-1.,1.-a.y/S.y*2.,0.,1.);}`;
const RF = HEAD + `varying vec4 vq;varying vec3 vw;varying float vy;void main(){float e=abs(vq.x),h=vq.y,core=1.-smoothstep(h-.5,h+.5,e);
 float P=15.,z=mod(T*(1.7+close*2.2)+vq.w*P-vq.z,P),pulse=exp(-z*.38)*smoothstep(0.,.18,z),glow=exp(-e*e/(h*h*14.+6.));
 float near=1.-smoothstep(3.,15.,vw.x),rest=.13+.2*near+close*.26*near;float c=(core*(rest+pulse*(1.-rest))+glow*pulse*.2)*vw.y*(1.-smoothstep(26.,48.,vw.z))*fade(vy);gl_FragColor=vec4(vec3(c)*vec3(1.,.985,.965),1.);}`;
// the ring itself, the pad in its gap, and the arc between them
const GV = CAM + `uniform float focal,seed;float n1(float x){return fract(sin(x*127.1+seed*311.7)*43758.5453);}
void main(){vec3 w=vec3(p.x,p.z,p.y);if(q.z>1.5){float k=q.y,e=k*(1.-k)*4.;w.y+=e*(.42+.5*(n1(floor(k*13.))-.5));w.x+=e*(n1(floor(k*13.)+9.)-.5)*.42;}vec3 c=view(w);vec2 a=scr(c,focal);if(q.z>1.5){vec2 t=normalize(scr(view(w+vec3(0.,0.,.1)),focal)-a+vec2(1e-4));a+=vec2(-t.y,t.x)*q.x*(1.3+q.w);}vq=q;vw=vec3(d,c.z);vy=a.y/S.y;gl_Position=vec4(a.x/S.x*2.-1.,1.-a.y/S.y*2.,0.,1.);}`;
const GF = HEAD + `uniform float spark,run;varying vec4 vq;varying vec3 vw;varying float vy;void main(){vec3 c;
 if(vq.z>1.5){float e=abs(vq.x);c=vec3(.75,.86,1.)*(exp(-e*e*5.)*1.6+exp(-e*e*.5)*.28)*spark;}
 else if(vq.z>.5){float g=vq.w;c=vec3(g)*(.5+.5*close)+vec3(.05);}
 else{float z=mod(run-vq.y,1.),p=exp(-z*7.)*smoothstep(0.,.02,z);float top=vq.w;c=vec3(top*(.26+.6*p+close*.44)+.02);}
 gl_FragColor=vec4(c*fade(vy),1.);}`;
const BF = HEAD + `uniform vec2 mid;uniform float focal,spark;varying vec2 v;void main(){vec2 q=(vec2(v.x*S.x,(1.-v.y)*S.y)-mid)/focal;q.y*=2.3;float d=length(q),y=1.-v.y,c=.0235+(exp(-d*d*26.)*.11+exp(-d*d*4.)*.045)*(1.+close*.7+spark*.35)*fade(y);c+=(hash(gl_FragCoord.xy)-.5)/170.;gl_FragColor=vec4(c,c,c+.004,1.);}`;
const DV = CAM + `uniform float focal;void main(){float l=fract(q.y+T*(.03+.03*q.z));vec3 w=vec3(p.x*(1.+l*l),.1+l*4.6,p.y*(1.+l*l));vec3 c=view(w);vec2 a=scr(c,focal);vq=vec4(smoothstep(0.,.08,l)*(1.-l)*(1.-l)*(.3+q.w));vw=vec3(0.);vy=a.y/S.y;gl_PointSize=max(1.,.03*focal/c.z);gl_Position=vec4(a.x/S.x*2.-1.,1.-a.y/S.y*2.,0.,1.);}`;
const DF = HEAD + `varying vec4 vq;varying vec3 vw;varying float vy;void main(){gl_FragColor=vec4(vec3(vq.x*fade(vy)*(.5+close*.5)),1.);}`;

const C8 = Math.cos(Math.PI / 8), random = (s) => () => (s = (s * 16807) % 2147483647) / 2147483647;
/** A point on the eight-sided ring at inner radius R; t runs 0 to 8, one per side, starting at the lower end of the right-hand side. */
const oct = (R, t) => {
  t = ((t % 8) + 8) % 8;
  const i = Math.floor(t), f = t - i, at = (k) => { const a = (k - 0.5) * Math.PI / 4; return [Math.cos(a) * R / C8, Math.sin(a) * R / C8]; };
  const a = at(i), b = at(i + 1);
  return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
};

function ribbon(V, pts, { w = 0.02, ph = 0, b = 1, pad = 0 }) {
  let s = 0;
  const dot = ([x, z], at) => { for (let k = 0; k < 8; k++) { const a = k * Math.PI / 4 + 0.39, c = a + Math.PI / 4; for (const [r, t] of [[0, a], [pad, a], [pad, c]]) V.push(x + Math.cos(t) * r, z + Math.sin(t) * r, 0, 1, 0, 9, at, ph, b); } };
  if (pad) dot(pts[0], 0);
  for (let i = 1; i < pts.length; i++) {
    const A = pts[i - 1], B = pts[i], L = Math.hypot(B[0] - A[0], B[1] - A[1]);
    if (L < 1e-4) continue;
    const dx = (B[0] - A[0]) / L, dz = (B[1] - A[1]) / L, N = Math.max(1, Math.ceil(L / 2.5));
    for (let k = 0; k < N; k++) for (const [f, e] of [[0, -1], [0, 1], [1, -1], [1, -1], [0, 1], [1, 1]]) { const t = (k + f) / N; V.push(A[0] + (B[0] - A[0]) * t, A[1] + (B[1] - A[1]) * t, e, dx, dz, w, s + L * t, ph, b); }
    s += L;
  }
  if (pad) dot(pts[pts.length - 1], s);
}

function tracks() {
  const r = random(41), V = [], rings = 60, per = 26, seg = per * 8, gap = 0.21, R0 = 3.6;
  const taken = Array.from({ length: rings + 4 }, () => new Uint8Array(seg)), at = (i) => ((i % seg) + seg) % seg;
  const free = (k, a, b) => { for (let i = a; i <= b; i++) if (taken[k][at(i)]) return false; return true; };
  const mark = (k, a, b) => { for (let i = a; i <= b; i++) taken[k][at(i)] = 1; };
  for (let k = 0; k < 16; k++) { const half = k < 4 ? 7 : 2; mark(k, per / 2 - half, per / 2 + half); } // leave room for the pad and its own way out
  for (let tries = 0, made = 0; tries < 15000 && made < 520; tries++) {
    let k = Math.floor(Math.pow(r(), 0.75) * rings), i = Math.floor(r() * seg), ok = true;
    const plan = [], legs = 1 + Math.floor(r() * 4);
    for (let l = 0; l < legs && ok; l++) {
      const len = Math.floor((8 + r() * 46) / (1 + k * 0.02)), hop = l < legs - 1 ? (r() < 0.5 ? -1 : 1) * (1 + Math.floor(r() * 3)) : 0, R = R0 + k * gap, da = Math.max(1, Math.round(Math.abs(hop) * gap / (R * 2 * Math.tan(Math.PI / 8)) * per));
      if (k + hop < 0 || k + hop >= rings || !free(k, i - 2, i + len + 2)) { ok = false; break; }
      for (let q = 0; ok && q <= Math.abs(hop); q++) if (hop && !free(k + Math.sign(hop) * q, i + len, i + len + da + 2)) ok = false;
      plan.push([k, i, i + len, hop, da]); i += len + da; k += hop;
    }
    if (!ok) continue;
    made++;
    const P = [];
    for (const [ring, a, b, hop, da] of plan) {
      mark(ring, a, b);
      const R = R0 + ring * gap;
      P.push(oct(R, a / per));
      for (let q = Math.floor(a / per) + 1; q < b / per; q++) P.push(oct(R, q));
      P.push(oct(R, b / per));
      for (let q = 0; hop && q <= Math.abs(hop); q++) mark(ring + Math.sign(hop) * q, b, b + da);
    }
    ribbon(V, P, { w: 0.021, ph: r(), b: 0.45 + r() * 0.55, pad: r() < 0.5 ? 0.075 : 0 });
  }
  const out = R0 + 15.5 * gap; // the pad's own trace, straight out through the rings
  ribbon(V, [[3.05, 0], [out, 0]], { w: 0.04, ph: 0.2, b: 1, pad: 0.1 });
  return V;
}

/** The ring as a solid bar, open on the right-hand side, plus the pad and the bar that closes it. */
function solids() {
  const V = [], tops = [], R = 2.55, half = 0.36, h = 0.3, end = 0.12;
  const quad = (pts, uv, kind, lum, to = V) => [0, 1, 2, 0, 2, 3].forEach((i) => to.push(pts[i][0], pts[i][2], pts[i][1], 0, 0, 0, uv[i], kind, lum));
  const ts = [1 - end, 1, 2, 3, 4, 5, 6, 7, 8, 8 + end];
  for (let i = 1; i < ts.length; i++) {
    const n = 8;
    for (let k = 0; k < n; k++) {
      const a = ts[i - 1] + (ts[i] - ts[i - 1]) * k / n, b = ts[i - 1] + (ts[i] - ts[i - 1]) * (k + 1) / n, ua = (a - 1) / 7, ub = (b - 1) / 7;
      const oa = oct(R + half, a), ob = oct(R + half, b), ia = oct(R - half, a), ib = oct(R - half, b);
      quad([[oa[0], 0, oa[1]], [ob[0], 0, ob[1]], [ob[0], h, ob[1]], [oa[0], h, oa[1]]], [ua, ub, ub, ua], 0, 0.1);
      quad([[ia[0], 0, ia[1]], [ib[0], 0, ib[1]], [ib[0], h, ib[1]], [ia[0], h, ia[1]]], [ua, ub, ub, ua], 0, 0.05);
      quad([[oa[0], h, oa[1]], [ob[0], h, ob[1]], [ib[0], h, ib[1]], [ia[0], h, ia[1]]], [ua, ub, ub, ua], 0, 1, tops);
    }
  }
  for (const t of [ts[0], ts[ts.length - 1]]) { const o = oct(R + half, t), i = oct(R - half, t), u = (t - 1) / 7; quad([[o[0], 0, o[1]], [i[0], 0, i[1]], [i[0], h, i[1]], [o[0], h, o[1]]], [u, u, u, u], 0, 0.16); }
  return { ring: V.concat(tops), R, h }; // walls first, then the tops that cover them
}

export function ring(box, { calm }) {
  const canvas = box.querySelector("canvas");
  let kit, gl, me = { close: 0, want: 0 }, W = 0, H = 0, q = 1, t = 9, rot = -0.5, spark = 0, next = 2.5, seed = 1;
  const start = () => {
    kit = gl1(canvas); if (!kit) { box.classList.add("still"); return; }
    gl = kit.gl;
    const A = [["p", 3], ["d", 2], ["q", 4]], back = kit.program(`attribute vec2 a;varying vec2 v;void main(){v=a*.5+.5;gl_Position=vec4(a,0.,1.);}`, BF, [["a", 2]]);
    const lines = kit.program(RV, RF, A), solid = kit.program(GV, GF, A), dust = kit.program(DV, DF, A), S = solids(), r = random(7);
    const pad = [], [px, pz] = [S.R, 0], top = [], bar = [], arc = [], dots = [];
    for (let k = 0; k < 28; k++) { const a = k / 28 * 6.2832, b = (k + 1) / 28 * 6.2832, R = 0.5; for (const [x, y, z] of [[0, S.h, 0], [Math.cos(a) * R, S.h, Math.sin(a) * R], [Math.cos(b) * R, S.h, Math.sin(b) * R]]) top.push(px + x, pz + z, y, 0, 0, 0, 0, 1, 1); for (const [c, y] of [[a, 0], [b, 0], [b, S.h], [a, 0], [b, S.h], [a, S.h]]) pad.push(px + Math.cos(c) * R, pz + Math.sin(c) * R, y, 0, 0, 0, 0, 1, 0.12); }
    const gapEnd = S.R * Math.tan(Math.PI / 8) * 0.76;
    for (const [x, z] of [[-0.36, -1], [0.36, -1], [0.36, 1], [-0.36, -1], [0.36, 1], [-0.36, 1]]) bar.push(px + x, pz + z * gapEnd, S.h, 0, 0, 0, 0, 1, 1);
    for (const sgn of [-1, 1]) for (let k = 0; k < 26; k++) for (const [f, e] of [[0, -1], [0, 1], [1, -1], [1, -1], [0, 1], [1, 1]]) { const u = (k + f) / 26; arc.push(px, pz + sgn * (0.5 + (gapEnd - 0.5) * u), S.h, 0, 0, e * 3, u, 2, 0.2); }
    for (let k = 0; k < 700; k++) { const a = r() * 6.2832, R = Math.pow(r(), 0.7) * 2.3; dots.push(Math.cos(a) * R, Math.sin(a) * R, 0, 0, 0, 0, r(), r(), r()); }
    const M = { lines: kit.mesh(tracks(), 9), ring: kit.mesh(S.ring, 9), pad: kit.mesh(pad.concat(top), 9), bar: kit.mesh(bar, 9), arc: kit.mesh(arc, 9), dots: kit.mesh(dots, 9) };
    const size = () => { const b = box.getBoundingClientRect(); W = b.width; H = b.height; if (!W || !H) return; const dpr = Math.min(devicePixelRatio || 1, 1.6) * q; canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr); };
    const draw = () => {
      if (!W || !H) return;
      gl.viewport(0, 0, canvas.width, canvas.height);
      const pitch = 0.5, dist = 17, room = Math.min(H * 0.62, W * 0.95), focal = Math.min(room * 1.95, W * 1.05), mid = [W / 2, H - room * 0.46];
      const u = { S: [W, H], K: 1, T: t, close: me.close, cam: [dist * Math.tan(pitch), Math.sin(pitch), Math.cos(pitch), dist], mid, rot, focal, spark: spark * (1 - me.close), seed, run: (t * (0.12 + me.close * 0.25)) % 1 };
      kit.draw(back, kit.screen, u, gl.TRIANGLE_STRIP);
      kit.draw(lines, M.lines, u, gl.TRIANGLES, true);
      gl.enable(gl.BLEND);
      kit.draw(solid, M.ring, u, gl.TRIANGLES); kit.draw(solid, M.pad, u, gl.TRIANGLES);
      if (me.close > 0.5) kit.draw(solid, M.bar, u, gl.TRIANGLES);
      kit.draw(solid, M.arc, u, gl.TRIANGLES, true); kit.draw(dust, M.dots, u, gl.POINTS, true);
    };
    const step = (dt) => {
      t += dt; rot += dt * 0.012; me.close += (me.want - me.close) * (1 - Math.exp(-dt * 7));
      next -= dt; spark = Math.max(0, spark - dt * 2.6);
      if (next < 0) { next = 2.4 + Math.random() * 4; spark = 1; seed = Math.random() * 50; } else if (spark > 0 && Math.random() < dt * 22) { seed = Math.random() * 50; spark = Math.min(1, spark + 0.12); }
    };
    size(); spark = calm.matches ? 0.8 : 0; draw(); box.classList.add("live");
    new ResizeObserver(() => { size(); draw(); }).observe(box);
    whileSeen(box, (dt) => { if (calm.matches) return; step(dt); draw(); }, { onQuality: (v) => { q = v; size(); } });
    me.draw = draw;
  };
  let begun = false;
  new IntersectionObserver((es) => { if (!begun && es.some((e) => e.isIntersecting)) { begun = true; try { start(); } catch (e) { box.classList.add("still"); console.warn("The footer picture stays still.", e); } } }, { rootMargin: "800px" }).observe(box);
  return { close(yes) { me.want = yes ? 1 : 0; if (calm.matches) { me.close = me.want; me.draw?.(); } } };
}
