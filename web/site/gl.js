// A very small WebGL 1 kit shared by the hero and the footer.
export function gl1(canvas, opts = {}) {
  const gl = canvas.getContext("webgl", { alpha: false, antialias: false, depth: false, powerPreference: "low-power", ...opts });
  if (!gl) return null;
  const quad = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, quad);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
  const shader = (kind, src) => {
    const s = gl.createShader(kind);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(s) || "shader failed");
    return s;
  };
  return {
    gl,
    program(vs, fs, attribs) {
      const p = gl.createProgram();
      gl.attachShader(p, shader(gl.VERTEX_SHADER, vs));
      gl.attachShader(p, shader(gl.FRAGMENT_SHADER, fs));
      attribs.forEach((a, i) => gl.bindAttribLocation(p, i, a[0]));
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(p) || "link failed");
      const u = {};
      for (let i = 0, n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i < n; i++) {
        const name = gl.getActiveUniform(p, i).name;
        u[name.replace("[0]", "")] = gl.getUniformLocation(p, name);
      }
      return { p, u, attribs, stride: attribs.reduce((a, b) => a + b[1], 0) * 4 };
    },
    mesh(data, floats) {
      const b = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, b);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.STATIC_DRAW);
      return { b, n: data.length / floats };
    },
    draw(P, mesh, uniforms, mode, add) {
      gl.useProgram(P.p);
      for (const k in uniforms) {
        const at = P.u[k], v = uniforms[k];
        if (at == null) continue;
        if (typeof v === "number") gl.uniform1f(at, v);
        else gl["uniform" + (v.size || v.length) + "fv"](at, v.data || v);
      }
      if (add) { gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE); } else gl.disable(gl.BLEND);
      gl.bindBuffer(gl.ARRAY_BUFFER, mesh.b);
      let off = 0;
      P.attribs.forEach(([, size], i) => { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, size, gl.FLOAT, false, P.stride, off); off += size * 4; });
      gl.drawArrays(mode, 0, mesh.n);
      P.attribs.forEach((_, i) => gl.disableVertexAttribArray(i));
    },
    screen: { b: quad, n: 4 },
    texture(img, unit) {
      const t = gl.createTexture();
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, img);
      for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
      return unit;
    },
  };
}

/** Runs `tick(dt)` only while `el` is on screen. Slows down and lowers `quality` when a phone can't keep up. */
export function whileSeen(el, tick, { onQuality } = {}) {
  let seen = false, last = 0, slow = 0, q = 1, id = 0;
  const loop = (now) => {
    id = 0;
    if (!seen) return;
    const dt = Math.min(0.1, Math.max(0.001, (now - last) / 1000));
    last = now;
    slow = dt > 0.034 ? slow + 1 : Math.max(0, slow - 0.5);
    if (slow > 24 && q > 0.5 && onQuality) { slow = 0; q *= 0.75; onQuality(q); }
    tick(dt);
    id = requestAnimationFrame(loop);
  };
  const io = new IntersectionObserver((es) => {
    seen = es[es.length - 1].isIntersecting && !document.hidden;
    if (seen && !id) { last = performance.now(); id = requestAnimationFrame(loop); }
  });
  io.observe(el);
  document.addEventListener("visibilitychange", () => { io.unobserve(el); io.observe(el); });
}
