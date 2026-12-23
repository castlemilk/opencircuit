// The hero picture, lit live. The board was ray traced once per light, so the page can mix the lights:
// three studio lights that follow the pointer, and the six lamps, each switched by the wave on its own trace.
// flow.webp holds, for every trace pixel, how far along its net it is (red), which channel (green) and coverage (blue).
import { gl1, whileSeen } from "./gl.js";

const VS = `attribute vec2 a;varying vec2 v;void main(){v=a*.5+.5;gl_Position=vec4(a,0.,1.);}`;
const FS = `precision highp float;varying vec2 v;
uniform sampler2D tBack,tSide,tFront,tA,tB,tFlow;uniform vec4 fit;uniform vec3 key;uniform vec2 px;uniform float T,flow;uniform float hz[6],on[6],lamp[6];
vec3 lin(vec3 c){return c*c*(c*.305306+.682171)+c*.012523;}
float hzOf(float i){for(int k=0;k<6;k++)if(abs(float(k)-i)<.5)return hz[k];return 0.;}
float onOf(float i){for(int k=0;k<6;k++)if(abs(float(k)-i)<.5)return on[k];return 0.;}
float lit(vec2 p){vec3 f=texture2D(tFlow,p).rgb;if(f.b<.04)return 0.;float d=f.r/f.b*200.,i=floor(f.g/f.b*8.+.5)-1.;if(i>5.5)return f.b*.16*flow;
 float w=fract(hzOf(i)*(T-d/70.));float s=smoothstep(0.,.05,w)*smoothstep(.54,.46,w)*smoothstep(.06,.3,f.b)*(.3+.7*pow(min(w*2.,1.),1.6));return f.b*s*onOf(i)*flow;}
void main(){vec2 p=(v-vec2(fit.zw))*fit.xy;p.y=1.-p.y;if(p.y<0.||p.x<0.||p.x>1.){gl_FragColor=vec4(0.0235,0.0235,0.0275,1.);return;}
 vec3 c=lin(texture2D(tBack,p).rgb)*key.x+lin(texture2D(tSide,p).rgb)*key.y+lin(texture2D(tFront,p).rgb)*key.z;
 vec3 A=lin(texture2D(tA,p).rgb),B=lin(texture2D(tB,p).rgb);
 c+=(A.r*lamp[0]+A.g*lamp[1]+A.b*lamp[2]+B.r*lamp[3]+B.g*lamp[4]+B.b*lamp[5])*vec3(1.,.965,.92)*2.6;
 float core=lit(p),halo=0.;for(int k=0;k<10;k++){float a=float(k)*2.39996,r=1.6+float(k)*1.05;halo+=lit(p+vec2(cos(a),sin(a))*r*px)*(1.-float(k)*.08);}
 c+=vec3(1.,.985,.96)*(core*1.1+halo*.055);
 c*=.92;c=clamp(c*(2.51*c+.03)/(c*(2.43*c+.59)+.14),0.,1.);c=pow(c,vec3(1./2.2));float g=fract(sin(dot(gl_FragCoord.xy,vec2(12.9898,78.233)))*43758.5453);
 c=max(c,vec3(.0235,.0235,.0275))+(g-.5)/255.;gl_FragColor=vec4(c,1.);}`;

const load = (src) => new Promise((ok, no) => { const i = new Image(); i.decoding = "async"; i.onload = () => ok(i); i.onerror = no; i.src = src; });

/** hz: six lamp rates. ends: how far along its net each lamp sits, in the flow map's millimetres. */
export async function relight(box, { base, hz, ends, calm }) {
  const canvas = box.querySelector("canvas"), kit = gl1(canvas);
  if (!kit) return null;
  const { gl } = kit, P = kit.program(VS, FS, [["a", 2]]);
  const pics = await Promise.all(["back.webp", "side.webp", "front.webp", "lamps-a.webp", "lamps-b.webp", "flow.webp"].map((n) => load(base + n)));
  const state = { on: new Float32Array(6).fill(1), want: [1, 1, 1, 1, 1, 1], lamp: new Float32Array(6), key: [0, 0, 0], aim: 0.35, t: 1.2, up: 0, W: 0, H: 0, q: 1 };
  gl.useProgram(P.p);
  ["tBack", "tSide", "tFront", "tA", "tB", "tFlow"].forEach((n, i) => gl.uniform1i(P.u[n], kit.texture(pics[i], i)));
  const ratio = pics[0].naturalWidth / pics[0].naturalHeight;
  let fit = [1, 1, 0, 0];
  const size = () => {
    const r = box.getBoundingClientRect();
    if (!r.width || !r.height) return;
    const dpr = Math.min(devicePixelRatio || 1, 1.75) * state.q;
    canvas.width = Math.round(r.width * dpr); canvas.height = Math.round(r.height * dpr);
    // cover, held to the bottom edge; on tall screens look at the lamps rather than the middle
    const a = r.width / r.height, wide = a > ratio;
    const w = wide ? 1 : ratio / a, h = wide ? a / ratio : 1, scale = !wide && a < 0.9 ? 0.72 : 1;
    const fx = a < 0.9 ? 0.6 : 0.5 + 0.12 * Math.max(0, w - 1);
    fit = [1 / (w * scale), 1 / (h * scale), 0.5 - w * scale * fx, 0];
    if (w * scale < 1) fit[2] = (1 - w * scale) / 2;
  };
  const wave = (i, t) => { const w = (((hz[i] * (t - ends[i] / 70)) % 1) + 1) % 1; return w < 0.51 ? 1 : 0; };
  const draw = () => {
    gl.viewport(0, 0, canvas.width, canvas.height);
    kit.draw(P, kit.screen, { fit, key: state.key, px: [1 / 1920, 1 / 1080], T: state.t, flow: state.up, hz: { data: new Float32Array(hz), size: 1 }, on: { data: state.on, size: 1 }, lamp: { data: state.lamp, size: 1 } }, gl.TRIANGLE_STRIP);
  };
  const step = (dt) => {
    state.t += dt; state.up = Math.min(1, state.up + dt / 1.6);
    const e = state.up * state.up * (3 - 2 * state.up), k = 1 - Math.exp(-dt * 5), x = state.aim;
    const want = [0.95 * (1 - 0.45 * x), 0.72 + 0.35 * (1 - x), 0.42 + 0.95 * x];
    for (let i = 0; i < 3; i++) state.key[i] += (want[i] * e - state.key[i]) * k;
    for (let i = 0; i < 6; i++) {
      state.on[i] += (state.want[i] - state.on[i]) * (1 - Math.exp(-dt * 9));
      const l = wave(i, state.t) * state.on[i] * e;
      state.lamp[i] += (l - state.lamp[i]) * (1 - Math.exp(-dt * (l > state.lamp[i] ? 30 : 14)));
    }
  };
  size(); step(0); if (calm.matches) for (let i = 0; i < 40; i++) step(0.05);
  draw(); box.classList.add("live");
  new ResizeObserver(() => { size(); draw(); }).observe(box);
  canvas.addEventListener("webglcontextlost", () => box.classList.remove("live"));
  whileSeen(box, (dt) => { if (calm.matches) return; step(dt); draw(); }, { onQuality: (q) => { state.q = q; size(); } });
  return {
    aim(x) { state.aim = Math.max(0, Math.min(1, x)); if (calm.matches) { step(0.3); draw(); } },
    set(i, yes) { state.want[i] = yes ? 1 : 0; if (calm.matches) { for (let k = 0; k < 12; k++) step(0.05); draw(); } },
  };
}
