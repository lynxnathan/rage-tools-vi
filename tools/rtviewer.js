// GPU path tracer for the workbench viewport: WebGL2 fragment shader over a CPU-built BVH of the
// same /look.glb the raster viewer shows (same baked albedo and normal textures, palette colours
// already in the GLB), traced at an internal render scale and upscaled with AMD FidelityFX FSR 1
// EASU + RCAS (shaders in tools/vendor/fsr, adapted from lebenwielarry/easu-rcas-shader, MIT, and
// AMD's FidelityFX-FSR, MIT). Ray-traced path, lights and shadows stay in shader; JavaScript only
// builds the BVH, packs the textures and draws fullscreen triangles.

const VS = `#version 300 es
precision highp float;
out vec2 uv;
void main() {
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  uv = p;
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}`;

const RT_UNIFORMS = `precision highp float;
precision highp int;
precision highp sampler2D;
precision highp sampler2DArray;

uniform sampler2D uTri;
uniform sampler2D uNodes;
uniform highp sampler2DArray uImg;
uniform int uTriW;
uniform int uNodeW;
uniform int uRoot;
uniform int uInternalW;
uniform int uInternalH;
uniform int uSamples;
uniform int uMaxBounces;
uniform int uShadows;
uniform vec3 uCamPos;
uniform vec3 uCamFwd;
uniform vec3 uCamRight;
uniform vec3 uCamUp;
uniform float uTanHalfFov;
uniform float uAspect;
uniform vec4 uMatA[32];
uniform vec4 uMatB[32];
uniform int uMatCount;
uniform int uSeed;
uniform vec3 uSunDir;
uniform vec3 uSunColor;
uniform vec3 uAmbient;
uniform vec3 uBackground;
`;

const RT_COMMON = `const float PI = 3.141592653589793;

// Per-pixel Cranley-Patterson rotation + R2 low-discrepancy sequence (Roberts 2018; Heitz et al.
// 2019 screen-space blue-noise decorrelation) for temporal subpixel/hemisphere samples.
vec2 hash22(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.xx + p3.yz) * p3.zy);
}
vec2 r2seq(int n, vec2 offset) {
  const float g = 1.32471795724474602596;
  const vec2 a = vec2(1.0 / g, 1.0 / (g * g));
  return fract(float(n) * a + offset);
}

vec4 triFetch(int tri, int k) {
  int idx = tri * 8 + k;
  return texelFetch(uTri, ivec2(idx % uTriW, idx / uTriW), 0);
}
vec4 nodeFetch(int n, int which) {
  int idx = n * 2 + which;
  return texelFetch(uNodes, ivec2(idx % uNodeW, idx / uNodeW), 0);
}

bool hitBox(vec3 lo, vec3 hi, vec3 ro, vec3 inv, float tmax, out float tnear) {
  vec3 t0 = (lo - ro) * inv;
  vec3 t1 = (hi - ro) * inv;
  vec3 tmin = min(t0, t1);
  vec3 tmaxv = max(t0, t1);
  float n = max(max(tmin.x, tmin.y), max(tmin.z, 0.0));
  float f = min(min(tmaxv.x, tmaxv.y), tmaxv.z);
  tnear = n;
  return f >= max(n, 0.0) && n < tmax;
}

bool triHit(vec3 ro, vec3 rd, vec3 p0, vec3 p1, vec3 p2, out float t, out float u, out float v) {
  vec3 e1 = p1 - p0;
  vec3 e2 = p2 - p0;
  vec3 pv = cross(rd, e2);
  float det = dot(e1, pv);
  if (abs(det) < 1e-9) return false;
  float inv = 1.0 / det;
  vec3 tv = ro - p0;
  u = dot(tv, pv) * inv;
  if (u < 0.0 || u > 1.0) return false;
  vec3 qv = cross(tv, e1);
  v = dot(rd, qv) * inv;
  if (v < 0.0 || u + v > 1.0) return false;
  t = dot(e2, qv) * inv;
  return t > 1e-4;
}

vec3 safeInv(vec3 rd) {
  return vec3(
    (abs(rd.x) < 1e-8) ? (rd.x >= 0.0 ? 1e8 : -1e8) : 1.0 / rd.x,
    (abs(rd.y) < 1e-8) ? (rd.y >= 0.0 ? 1e8 : -1e8) : 1.0 / rd.y,
    (abs(rd.z) < 1e-8) ? (rd.z >= 0.0 ? 1e8 : -1e8) : 1.0 / rd.z
  );
}

bool traceScene(vec3 ro, vec3 rd, out float tHit, out float uHit, out float vHit, out int triHitOut) {
  vec3 inv = safeInv(rd);
  tHit = 1e20;
  triHitOut = -1;
  uHit = 0.0; vHit = 0.0;
  int stack[64];
  int sp = 0;
  stack[sp++] = uRoot;
  while (sp > 0) {
    int node = stack[--sp];
    vec4 a = nodeFetch(node, 0);
    vec4 b = nodeFetch(node, 1);
    float tn;
    if (!hitBox(a.xyz, b.xyz, ro, inv, tHit, tn)) continue;
    int right = int(b.w);
    if (right < 0) {
      int start = int(a.w);
      int count = -right;
      for (int i = 0; i < count; i++) {
        int ti = start + i;
        vec3 p0 = triFetch(ti, 0).xyz;
        vec3 p1 = triFetch(ti, 2).xyz;
        vec3 p2 = triFetch(ti, 4).xyz;
        float t, u, v;
        if (triHit(ro, rd, p0, p1, p2, t, u, v) && t < tHit) {
          tHit = t; uHit = u; vHit = v; triHitOut = ti;
        }
      }
    } else if (sp < 62) {
      stack[sp++] = int(a.w);
      stack[sp++] = right;
    }
  }
  return triHitOut >= 0;
}

bool occluded(vec3 ro, vec3 rd, float maxT) {
  vec3 inv = safeInv(rd);
  int stack[64];
  int sp = 0;
  stack[sp++] = uRoot;
  while (sp > 0) {
    int node = stack[--sp];
    vec4 a = nodeFetch(node, 0);
    vec4 b = nodeFetch(node, 1);
    float tn;
    if (!hitBox(a.xyz, b.xyz, ro, inv, maxT, tn)) continue;
    int right = int(b.w);
    if (right < 0) {
      int start = int(a.w);
      int count = -right;
      for (int i = 0; i < count; i++) {
        int ti = start + i;
        vec3 p0 = triFetch(ti, 0).xyz;
        vec3 p1 = triFetch(ti, 2).xyz;
        vec3 p2 = triFetch(ti, 4).xyz;
        float t, u, v;
        if (triHit(ro, rd, p0, p1, p2, t, u, v) && t < maxT) return true;
      }
    } else if (sp < 62) {
      stack[sp++] = int(a.w);
      stack[sp++] = right;
    }
  }
  return false;
}

vec2 uvGrad(vec3 p0, vec3 p1, vec3 p2, vec2 uv0, vec2 uv1, vec2 uv2, vec3 dP) {
  vec3 e1 = p1 - p0, e2 = p2 - p0;
  float e11 = dot(e1, e1), e12 = dot(e1, e2), e22 = dot(e2, e2);
  float det = e11 * e22 - e12 * e12;
  if (abs(det) < 1e-16) return vec2(0.0);
  float b1 = dot(dP, e1), b2 = dot(dP, e2);
  float du = (b1 * e22 - b2 * e12) / det;
  float dv = (e11 * b2 - e12 * b1) / det;
  return du * (uv1 - uv0) + dv * (uv2 - uv0);
}

// Texture filtering in a ray tracer: primary hits get analytic UV differentials from the camera ray
// footprint (Igehy 1999); secondary hits use a propagated ray-cone footprint (Akenine-Moller et al.,
// Ray Tracing Gems 2019 / JCGT 2021). textureGrad lets the GPU do anisotropic mip filtering instead
// of the old distance-only textureLod guess.
void shadePoint(int tri, float u, float v, vec3 rd, float t, vec3 dDdx, vec3 dDdy, float footprint, int depth,
                out vec3 albedo, out vec3 N, out vec2 uv, out int mat, out vec3 Ng, out vec3 hairT, out vec3 faceN) {
  vec4 t0 = triFetch(tri, 0);
  vec4 t1 = triFetch(tri, 1);
  vec4 t2 = triFetch(tri, 2);
  vec4 t3 = triFetch(tri, 3);
  vec4 t4 = triFetch(tri, 4);
  vec4 t5 = triFetch(tri, 5);
  vec4 t6 = triFetch(tri, 6);
  vec4 t7 = triFetch(tri, 7);
  float w = 1.0 - u - v;
  vec3 p0 = t0.xyz, p1 = t2.xyz, p2 = t4.xyz;
  vec3 n0 = vec3(t0.w, t1.xy), n1 = vec3(t2.w, t3.xy), n2 = vec3(t4.w, t5.xy);
  vec2 uv0 = t1.zw, uv1 = t3.zw, uv2 = t5.zw;
  uv = uv0 * w + uv1 * u + uv2 * v;
  mat = int(t6.x + 0.5);
  vec3 e1 = p1 - p0, e2 = p2 - p0;
  vec3 triN = cross(e1, e2);
  faceN = normalize(triN + vec3(1e-12));
  if (dot(faceN, rd) > 0.0) faceN = -faceN;
  vec3 ng = n0 * w + n1 * u + n2 * v;
  if (dot(ng, ng) < 1e-12) ng = triN;
  if (dot(ng, ng) < 1e-12) ng = vec3(0.0, 1.0, 0.0);
  ng = normalize(ng);
  if (dot(ng, rd) > 0.0) ng = -ng;
  Ng = ng;
  hairT = normalize(t7.xyz);
  vec2 dUVdx, dUVdy;
  if (depth == 0) {
    vec3 dPdx = t * dDdx, dPdy = t * dDdy;
    float denom = dot(rd, triN);
    if (abs(denom) > 1e-12) {
      dPdx += (-dot(t * dDdx, triN) / denom) * rd;
      dPdy += (-dot(t * dDdy, triN) / denom) * rd;
    }
    dUVdx = uvGrad(p0, p1, p2, uv0, uv1, uv2, dPdx);
    dUVdy = uvGrad(p0, p1, p2, uv0, uv1, uv2, dPdy);
  } else {
    vec3 T = normalize(t6.yzw), B = normalize(t7.xyz);
    dUVdx = uvGrad(p0, p1, p2, uv0, uv1, uv2, footprint * T);
    dUVdy = uvGrad(p0, p1, p2, uv0, uv1, uv2, footprint * B);
  }
  int mi = clamp(mat, 0, uMatCount - 1);
  vec4 ma = uMatA[mi];
  vec4 mb = uMatB[mi];
  vec3 factor = vec3(ma.z, ma.w, mb.x);
  int al = int(ma.x + 0.5);
  int nl = int(ma.y + 0.5);
  // webglb converts SixNG's OBJ UVs to glTF's V convention (V flipped); the hair swatch
  // gradient is authored top-down for the raw hair UVs, so only hair flips V here.
  bool hairMat = mb.z > 0.5;
  vec2 texUV = hairMat ? vec2(uv.x, 1.0 - uv.y) : uv;
  vec2 texDx = hairMat ? vec2(dUVdx.x, -dUVdx.y) : dUVdx;
  vec2 texDy = hairMat ? vec2(dUVdy.x, -dUVdy.y) : dUVdy;
  vec3 base = (al >= 0) ? pow(textureGrad(uImg, vec3(texUV, float(al)), texDx, texDy).rgb, vec3(2.2)) : vec3(1.0);
  albedo = base * factor;
  N = ng;
  if (nl >= 0) {
    vec3 ntex = textureGrad(uImg, vec3(texUV, float(nl)), texDx, texDy).rgb;
    float nx = ntex.r * 2.0 - 1.0;
    float ny = ntex.g * 2.0 - 1.0;
    float nz = sqrt(max(0.0, 1.0 - nx * nx - ny * ny));
    vec3 T = normalize(t6.yzw);
    vec3 B = normalize(t7.xyz);
    vec3 bent = normalize(T * nx + B * ny + ng * nz);
    if (dot(bent, rd) > 0.0) bent = -bent;
    N = bent;
  }
}

vec3 background() { return uBackground; }

`;

const RAY_FS = `#version 300 es
${RT_UNIFORMS}
layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outColor2;
${RT_COMMON}
void main() {
  vec3 accum = vec3(0.0);
  vec3 sq = vec3(0.0);
  int spp = max(uSamples, 1);
  vec2 pRot = hash22(gl_FragCoord.xy + 0.5);
  vec2 pRot2 = hash22(gl_FragCoord.yx + vec2(37.1, 17.3));
  float pixelSize = 2.0 * uTanHalfFov / float(uInternalH);
  for (int sy = 0; sy < spp; sy++) {
    for (int sx = 0; sx < spp; sx++) {
      int sampleIndex = uSeed * spp * spp + sy * spp + sx;
      vec2 jit = r2seq(sampleIndex, pRot);
      float fx = gl_FragCoord.x - 0.5 + (float(sx) + jit.x) / float(spp);
      float fy = gl_FragCoord.y - 0.5 + (float(sy) + jit.y) / float(spp);
      vec2 ndc = vec2((fx / float(uInternalW)) * 2.0 - 1.0, (fy / float(uInternalH)) * 2.0 - 1.0);
      vec3 rd = normalize(uCamFwd + uCamRight * ndc.x * uTanHalfFov * uAspect + uCamUp * ndc.y * uTanHalfFov);
      // Primary ray differentials for texture LOD: rays through neighbouring internal pixels.
      vec2 dndc = vec2(2.0 / float(uInternalW), 2.0 / float(uInternalH));
      vec3 rdX = normalize(uCamFwd + uCamRight * (ndc.x + dndc.x) * uTanHalfFov * uAspect + uCamUp * ndc.y * uTanHalfFov);
      vec3 rdY = normalize(uCamFwd + uCamRight * ndc.x * uTanHalfFov * uAspect + uCamUp * (ndc.y + dndc.y) * uTanHalfFov);
      vec3 dDdx = rdX - rd, dDdy = rdY - rd;
      vec3 ro = uCamPos;
      vec3 tp = vec3(1.0);
      vec3 rad = vec3(0.0);
      float footprint = 0.0;
      for (int depth = 0; depth <= uMaxBounces; depth++) {
        float t, u, v;
        int tri;
        if (!traceScene(ro, rd, t, u, v, tri)) {
          if (depth == 0) rad = background();
          else rad += tp * uAmbient * 1.15;
          break;
        }
        vec3 pos = ro + rd * t;
        footprint += max(t, 0.01) * pixelSize;
        vec3 albedo, N, Ng, hairT, faceN;
        vec2 uv;
        int mat;
        shadePoint(tri, u, v, rd, t, dDdx, dDdy, footprint, depth, albedo, N, uv, mat, Ng, hairT, faceN);
        vec3 sunDir = normalize(uSunDir);
        vec3 sunCol = uSunColor;
        vec3 ambCol = uAmbient;
        float hair = uMatB[mat].z;
        float ndl = max(dot(N, sunDir), 0.0);
        float vis = 1.0;
        // Robust secondary-ray spawn: bias along the true triangle normal (NVIDIA DXR
        // self-intersection avoidance, 2023) rather than the interpolated/normal-mapped normal.
        vec3 shadowOrigin = pos + faceN * 0.0025 + N * 0.0005;
        if (uShadows == 1 && ndl > 0.0) {
          if (occluded(shadowOrigin, sunDir, 100.0)) vis = 0.0;
        }
        if (hair > 0.5) {
          // Hair: Kajiya-Kay / Marschner-style strand shading (Kajiya & Kay 1989): diffuse is a
          // function of the strand tangent T (not the flat ribbon normal), with two shifted
          // anisotropic highlights and softened self-shadowing so dense cards do not go black.
          vec3 T = normalize(hairT + vec3(1e-6));
          float td = dot(T, sunDir);
          float sinTL = sqrt(max(1.0 - td * td, 0.0));
          float diff = 0.20 + 0.80 * sinTL;
          diff *= (0.76 + 0.24 * max(dot(N, sunDir), 0.0));
          vec3 H = normalize(sunDir - rd);
          float th = dot(T, H);
          float sinTH = sqrt(max(1.0 - th * th, 0.0));
          float spec1 = pow(sinTH, 110.0) * 0.22;
          vec3 T2 = normalize(T + N * 0.16);
          float th2 = dot(T2, H);
          float sin2 = sqrt(max(1.0 - th2 * th2, 0.0));
          float spec2 = pow(sin2, 36.0) * 0.12;
          float lightVis = mix(1.0, vis, 0.22);
          float specVis = mix(1.0, vis, 0.35);
          rad += tp * (albedo * sunCol * diff * 0.72 * lightVis
                       + sunCol * (spec1 + spec2) * vec3(1.0, 0.84, 0.66) * specVis);
          if (depth == 0) rad += tp * albedo * ambCol * 0.95;
        } else {
          vec3 H = normalize(sunDir - rd);
          float spec = pow(max(dot(N, H), 0.0), 48.0) * 0.05;
          rad += tp * (albedo * sunCol * ndl * vis + sunCol * spec * vis);
          if (depth == 0) rad += tp * albedo * ambCol * (0.82 + 0.18 * N.y);
          else rad += tp * albedo * ambCol * 0.35;
        }
        if (depth >= uMaxBounces) break;
        vec3 up = abs(N.y) < 0.99 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0);
        vec3 tt = normalize(cross(up, N));
        vec3 bb = cross(N, tt);
        vec2 q = r2seq(sampleIndex + depth * 10087, pRot2);
        float phi = 2.0 * PI * q.x;
        float rr = sqrt(q.y);
        vec3 nd = normalize(tt * (rr * cos(phi)) + bb * (rr * sin(phi)) + N * sqrt(max(0.0, 1.0 - q.y)));
        tp *= albedo;
        ro = pos + faceN * 0.0025 + N * 0.001;
        rd = nd;
      }
      accum += rad;
      vec3 rcl = clamp(rad, vec3(0.0), vec3(8.0));
      sq += rcl * rcl;
    }
  }
  // Linear radiance; tone mapping happens in RESOLVE_FS after temporal accumulation.
  outColor = vec4(accum / float(spp * spp), 1.0);
  outColor2 = vec4(sq / float(spp * spp), 1.0);
}`;

const GBUFFER_FS = `#version 300 es
${RT_UNIFORMS}
layout(location = 0) out vec4 outNormalDepth;
layout(location = 1) out vec4 outAlbedo;
${RT_COMMON}
void main() {
  vec2 ndc = vec2((gl_FragCoord.x / float(uInternalW)) * 2.0 - 1.0, (gl_FragCoord.y / float(uInternalH)) * 2.0 - 1.0);
  vec3 rd = normalize(uCamFwd + uCamRight * ndc.x * uTanHalfFov * uAspect + uCamUp * ndc.y * uTanHalfFov);
  vec2 dndc = vec2(2.0 / float(uInternalW), 2.0 / float(uInternalH));
  vec3 rdX = normalize(uCamFwd + uCamRight * (ndc.x + dndc.x) * uTanHalfFov * uAspect + uCamUp * ndc.y * uTanHalfFov);
  vec3 rdY = normalize(uCamFwd + uCamRight * ndc.x * uTanHalfFov * uAspect + uCamUp * (ndc.y + dndc.y) * uTanHalfFov);
  float t, u, v;
  int tri;
  if (!traceScene(uCamPos, rd, t, u, v, tri)) {
    outNormalDepth = vec4(0.0, 0.0, 1.0, 1e6);
    outAlbedo = vec4(0.0);
    return;
  }
  vec3 albedo, N, Ng, hairT, faceN;
  vec2 uv;
  int mat;
  float footprint = max(t, 0.01) * 2.0 * uTanHalfFov / float(uInternalH);
  shadePoint(tri, u, v, rd, t, rdX - rd, rdY - rd, footprint, 0, albedo, N, uv, mat, Ng, hairT, faceN);
  outNormalDepth = vec4(N, t);
  outAlbedo = vec4(albedo, 1.0);
}`;

// SVGF-style demodulation + edge-stopping a-trous spatial reconstruction (Schied et al., HPG 2017,
// "Spatiotemporal Variance-Guided Filtering"; NVIDIA Falcor). Temporal mean and variance come from
// the accumulated linear radiance and radiance-squared moments; albedo demodulation preserves
// texture detail while the filter smooths path-tracing noise.
const DEMOD_FS = `#version 300 es
precision highp float;
in vec2 uv;
uniform sampler2D uAcc;
uniform sampler2D uAccSq;
uniform sampler2D uAlbedo;
uniform float uCount;
out vec4 fragColor;
void main() {
  vec4 alb = texture(uAlbedo, uv);
  if (alb.a < 0.5) { fragColor = vec4(0.0); return; }
  vec3 mean = texture(uAcc, uv).rgb / uCount;
  vec3 meanSq = texture(uAccSq, uv).rgb / uCount;
  vec3 a = max(alb.rgb, vec3(0.03));
  vec3 irr = mean / a;
  vec3 irrSq = meanSq / (a * a);
  vec3 v = max(irrSq - irr * irr, vec3(0.0));
  float vl = dot(v, vec3(0.2126, 0.7152, 0.0722));
  vl = (vl >= 0.0 && vl <= 4.0) ? vl : (vl > 4.0 ? 4.0 : 0.0);
  fragColor = vec4(irr, vl);
}`;

const ATROUS_FS = `#version 300 es
precision highp float;
in vec2 uv;
uniform sampler2D uIrr;
uniform sampler2D uNormalDepth;
uniform sampler2D uAlbedo;
uniform vec2 uTexel;
uniform int uStep;
out vec4 fragColor;
float kw(int i) {
  int a = abs(i);
  return a == 0 ? 6.0 : (a == 1 ? 4.0 : 1.0);
}
void main() {
  vec4 albP = texture(uAlbedo, uv);
  if (albP.a < 0.5) { fragColor = vec4(0.0); return; }
  vec4 c = texture(uIrr, uv);
  vec4 ndP = texture(uNormalDepth, uv);
  vec3 np = ndP.xyz;
  float zp = ndP.w;
  float lp = dot(c.rgb, vec3(0.2126, 0.7152, 0.0722));
  float varP = c.a;
  vec3 sum = vec3(0.0);
  float wsum = 0.0;
  for (int dy = -2; dy <= 2; dy++) {
    for (int dx = -2; dx <= 2; dx++) {
      vec2 q = uv + vec2(float(dx), float(dy)) * uTexel * float(uStep);
      vec4 albQ = texture(uAlbedo, q);
      if (albQ.a < 0.5) continue;
      vec4 ndQ = texture(uNormalDepth, q);
      vec4 cQ = texture(uIrr, q);
      float varSafe = max(varP, 0.0);
      float wz = exp(-abs(zp - ndQ.w) / (0.02 * abs(zp) + 1e-4));
      float wn = pow(clamp(dot(np, ndQ.xyz), 0.0, 1.0), 128.0);
      float lq = dot(cQ.rgb, vec3(0.2126, 0.7152, 0.0722));
      float wl = exp(-abs(lp - lq) / (4.0 * sqrt(varSafe + 1e-6) + 1e-4));
      float w = wz * wn * wl * kw(dx) * kw(dy);
      if (w > 0.0) { sum += cQ.rgb * w; wsum += w; }
    }
  }
  vec3 outC = wsum > 1e-6 ? sum / wsum : c.rgb;
  if (isnan(outC.x) || isnan(outC.y) || isnan(outC.z)) outC = c.rgb;
  fragColor = vec4(outC, c.a);
}`;

const LDR_FS = `#version 300 es
precision highp float;
in vec2 uv;
uniform sampler2D uIrr;
uniform sampler2D uAlbedo;
uniform vec3 uBackground;
out vec4 fragColor;
void main() {
  vec4 alb = texture(uAlbedo, uv);
  vec3 color = alb.a < 0.5 ? uBackground : texture(uIrr, uv).rgb * alb.rgb;
  color *= 0.90;
  color = (color * (2.51 * color + 0.03)) / (color * (2.43 * color + 0.59) + 0.14);
  color = pow(clamp(color, 0.0, 1.0), vec3(1.0 / 2.2));
  fragColor = vec4(color, 1.0);
}`;

const LINEAR_FS = `#version 300 es
precision highp float;
in vec2 uv;
uniform sampler2D colorTexture;
uniform int uOutputIsCanvas;
out vec4 fragColor;
void main() {
  fragColor = texture(colorTexture, uv);
}`;

function compile(gl, type, src, label) {
  const sh = gl.createShader(type);
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(sh);
    gl.deleteShader(sh);
    throw new Error(label + ' shader: ' + log);
  }
  return sh;
}
function program(gl, fs, label) {
  const vs = compile(gl, gl.VERTEX_SHADER, VS, label + ' vs');
  const fsh = compile(gl, gl.FRAGMENT_SHADER, fs, label + ' fs');
  const p = gl.createProgram();
  gl.attachShader(p, vs); gl.attachShader(p, fsh); gl.linkProgram(p);
  gl.deleteShader(vs); gl.deleteShader(fsh);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(p); gl.deleteProgram(p);
    throw new Error(label + ' link: ' + log);
  }
  return p;
}
function uniforms(gl, p, names) {
  const out = {};
  for (const n of names) out[n] = gl.getUniformLocation(p, n);
  return out;
}

function parseGlb(buf) {
  const dv = new DataView(buf);
  if (dv.getUint32(0, true) !== 0x46546c67) throw new Error('not a GLB');
  const total = dv.getUint32(8, true);
  let at = 12, json = null, bin = null;
  while (at + 8 <= total) {
    const len = dv.getUint32(at, true);
    const type = dv.getUint32(at + 4, true);
    const chunk = new Uint8Array(buf, at + 8, len);
    if (type === 0x4e4f534a) json = JSON.parse(new TextDecoder().decode(chunk));
    else if (type === 0x004e4942) bin = chunk;
    at += 8 + len;
  }
  if (!json || !bin) throw new Error('GLB chunks missing');
  return { json, bin };
}

function readAccessor(gltf, bin, index) {
  const a = gltf.accessors[index];
  const bv = gltf.bufferViews[a.bufferView];
  const offset = (bv.byteOffset || 0) + (a.byteOffset || 0);
  const comps = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4 }[a.type];
  const n = a.count * comps;
  const base = bin.byteOffset + offset;
  const out = (() => {
    switch (a.componentType) {
      case 5126: return new Float32Array(bin.buffer, base, n);
      case 5125: return new Uint32Array(bin.buffer, base, n);
      case 5123: return new Uint16Array(bin.buffer, base, n);
      case 5121: return new Uint8Array(bin.buffer, base, n);
      default: throw new Error('unknown accessor component ' + a.componentType);
    }
  })();
  return { data: out, comps, count: a.count };
}

function pngSize(bytes) {
  if (bytes.length < 24 || bytes[0] !== 0x89 || bytes[1] !== 0x50) return null;
  const w = (bytes[16] << 24) | (bytes[17] << 16) | (bytes[18] << 8) | bytes[19];
  const h = (bytes[20] << 24) | (bytes[21] << 16) | (bytes[22] << 8) | bytes[23];
  return [w, h];
}

export function createRayTracer(canvas, opts = {}) {
  const notify = typeof opts.onStage === 'function' ? opts.onStage : () => {};
  const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, preserveDrawingBuffer: true, powerPreference: 'high-performance' });
  if (!gl) return null;
  if (!gl.getExtension('EXT_color_buffer_float') || !gl.getExtension('EXT_float_blend')) return null;
  const canAccumulate = true;

  let rayProg = null, rayU = null;
  let gbufProg = null, gbufU = null;
  let demodProg = null, demodU = null;
  let atrousProg = null, atrousU = null;
  let ldrProg = null, ldrU = null;
  let easuProg = null, easuU = null;
  let rcasProg = null, rcasU = null;
  let linearProg = null, linearU = null;
  let vao = null;
  let ready = false;
  let pendingLoad = null;
  const MAX_SAMPLES = Math.max(1, Math.min(256, Number(new URLSearchParams(location.search).get('rt_samples') || 16)));
  let gbufTarget = null, accTarget = null, irrA = null, irrB = null;
  let accCount = 0, accSeed = 0, accKey = '', sceneVersion = 0;

  let triTex = null, nodeTex = null, imgTex = null;
  let triW = 1, nodeW = 1, rootIndex = 0;
  let matA = new Float32Array(32 * 4), matB = new Float32Array(32 * 4), matCount = 1;
  let imgSize = 1024;

  let rtFbo = null, rtTex = null, rtW = 0, rtH = 0;
  let upFbo = null, upTex = null, upW = 0, upH = 0;
  let settings = { bounces: 1, spp: 1, shadows: true, scale: 0.67, upscaler: 'fsr' };
  // Scene/ambiance frame (next task replaces these placeholders with an actual environment/sky/ground).
  const sceneLight = {
    sunDir: [0.38, 0.86, -0.34],
    sunColor: [1.45, 1.34, 1.16],
    ambient: [0.26, 0.28, 0.32],
    background: [0.0065, 0.0077, 0.0095],
  };

  function ensureFbo(fbo, tex, w, h) {
    if (fbo && tex && rtW === w && rtH === h && arguments[4] === 'rt') return [fbo, tex];
    return [fbo, tex];
  }
  function makeTarget(w, h) {
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    const fbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    const ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    if (!ok) throw new Error('framebuffer incomplete');
    return { fbo, tex, w, h };
  }
  let rtTarget = null, upTarget = null;

  function deleteTarget(t) {
    if (!t) return;
    gl.deleteFramebuffer(t.fbo);
    if (t.textures) for (const tex of t.textures) gl.deleteTexture(tex);
    else if (t.tex) gl.deleteTexture(t.tex);
  }

  function makeMultiFloatTarget(w, h, count) {
    const textures = [];
    const attachments = [];
    const fbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    for (let i = 0; i < count; i++) {
      const tex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, w, h, 0, gl.RGBA, gl.HALF_FLOAT, null);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, tex, 0);
      textures.push(tex);
      attachments.push(gl.COLOR_ATTACHMENT0 + i);
    }
    gl.drawBuffers(attachments);
    const ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    if (!ok) throw new Error('multi float framebuffer incomplete');
    return { fbo, tex: textures[0], tex2: textures[count > 1 ? 1 : 0], textures, w, h };
  }

  function makeFloatTarget(w, h) {
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    if (canAccumulate) gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, w, h, 0, gl.RGBA, gl.HALF_FLOAT, null);
    else gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    const fbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    const ok = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    if (!ok) throw new Error('float framebuffer incomplete');
    return { fbo, tex, w, h };
  }

  async function initPrograms() {
    const traceUniforms = ['uTri', 'uNodes', 'uImg', 'uTriW', 'uNodeW', 'uRoot', 'uInternalW', 'uInternalH',
      'uSamples', 'uMaxBounces', 'uShadows', 'uCamPos', 'uCamFwd', 'uCamRight', 'uCamUp', 'uTanHalfFov', 'uAspect', 'uMatA', 'uMatB', 'uMatCount', 'uSeed',
      'uSunDir', 'uSunColor', 'uAmbient', 'uBackground'];
    rayProg = program(gl, RAY_FS, 'ray');
    rayU = uniforms(gl, rayProg, traceUniforms);
    gbufProg = program(gl, GBUFFER_FS, 'gbuffer');
    gbufU = uniforms(gl, gbufProg, traceUniforms);
    const shaders = await Promise.all([
      fetch('/vendor/fsr/easu.frag').then(r => r.text()),
      fetch('/vendor/fsr/rcas.frag').then(r => r.text()),
    ]);
    easuProg = program(gl, shaders[0], 'easu');
    easuU = uniforms(gl, easuProg, ['colorTexture', 'sharpness', 'inputViewport', 'inputResolution', 'outputResolution']);
    rcasProg = program(gl, shaders[1], 'rcas');
    rcasU = uniforms(gl, rcasProg, ['colorTexture', 'sharpness', 'inputViewport', 'inputResolution', 'outputResolution']);
    linearProg = program(gl, LINEAR_FS, 'linear');
    linearU = uniforms(gl, linearProg, ['colorTexture', 'uOutputIsCanvas']);
    demodProg = program(gl, DEMOD_FS, 'demod');
    demodU = uniforms(gl, demodProg, ['uAcc', 'uAccSq', 'uAlbedo', 'uCount']);
    atrousProg = program(gl, ATROUS_FS, 'atrous');
    atrousU = uniforms(gl, atrousProg, ['uIrr', 'uNormalDepth', 'uAlbedo', 'uTexel', 'uStep']);
    ldrProg = program(gl, LDR_FS, 'ldr');
    ldrU = uniforms(gl, ldrProg, ['uIrr', 'uAlbedo', 'uBackground']);
    vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
  }

  function uploadFloatTexture(data, width, height) {
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, width, height, 0, gl.RGBA, gl.FLOAT, data);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return tex;
  }

  function buildBvh(pos, nrm, uv, mat, triCount) {
    const order = new Uint32Array(triCount);
    const cen = new Float32Array(triCount * 3);
    const bmin = new Float32Array(triCount * 3);
    const bmax = new Float32Array(triCount * 3);
    for (let i = 0; i < triCount; i++) {
      order[i] = i;
      const o = i * 9;
      let cx = 0, cy = 0, cz = 0;
      for (let k = 0; k < 3; k++) {
        const x = pos[o + k * 3], y = pos[o + k * 3 + 1], z = pos[o + k * 3 + 2];
        cx += x; cy += y; cz += z;
        if (k === 0) { bmin[i * 3] = bmax[i * 3] = x; bmin[i * 3 + 1] = bmax[i * 3 + 1] = y; bmin[i * 3 + 2] = bmax[i * 3 + 2] = z; }
        else {
          bmin[i * 3] = Math.min(bmin[i * 3], x); bmax[i * 3] = Math.max(bmax[i * 3], x);
          bmin[i * 3 + 1] = Math.min(bmin[i * 3 + 1], y); bmax[i * 3 + 1] = Math.max(bmax[i * 3 + 1], y);
          bmin[i * 3 + 2] = Math.min(bmin[i * 3 + 2], z); bmax[i * 3 + 2] = Math.max(bmax[i * 3 + 2], z);
        }
      }
      cen[i * 3] = cx / 3; cen[i * 3 + 1] = cy / 3; cen[i * 3 + 2] = cz / 3;
    }
    const nodes = [];
    const LEAF = 4;
    function build(start, end) {
      let mnx = Infinity, mny = Infinity, mnz = Infinity, mxx = -Infinity, mxy = -Infinity, mxz = -Infinity;
      let cmnx = Infinity, cmny = Infinity, cmnz = Infinity, cmxx = -Infinity, cmxy = -Infinity, cmxz = -Infinity;
      for (let i = start; i < end; i++) {
        const t = order[i];
        mnx = Math.min(mnx, bmin[t * 3]); mny = Math.min(mny, bmin[t * 3 + 1]); mnz = Math.min(mnz, bmin[t * 3 + 2]);
        mxx = Math.max(mxx, bmax[t * 3]); mxy = Math.max(mxy, bmax[t * 3 + 1]); mxz = Math.max(mxz, bmax[t * 3 + 2]);
        cmnx = Math.min(cmnx, cen[t * 3]); cmny = Math.min(cmny, cen[t * 3 + 1]); cmnz = Math.min(cmnz, cen[t * 3 + 2]);
        cmxx = Math.max(cmxx, cen[t * 3]); cmxy = Math.max(cmxy, cen[t * 3 + 1]); cmxz = Math.max(cmxz, cen[t * 3 + 2]);
      }
      const count = end - start;
      if (count <= LEAF) {
        const idx = nodes.length;
        nodes.push([mnx, mny, mnz, start, mxx, mxy, mxz, -count]);
        return idx;
      }
      const ex = cmxx - cmnx, ey = cmxy - cmny, ez = cmxz - cmnz;
      const axis = (ex >= ey && ex >= ez) ? 0 : (ey >= ez ? 1 : 2);
      if (ex + ey + ez < 1e-9) {
        const idx = nodes.length;
        nodes.push([mnx, mny, mnz, start, mxx, mxy, mxz, -count]);
        return idx;
      }
      const mid = (start + end) >> 1;
      const sub = Array.from(order.subarray(start, end));
      sub.sort((a, b) => cen[a * 3 + axis] - cen[b * 3 + axis]);
      order.set(sub, start);
      const left = build(start, mid);
      const right = build(mid, end);
      const idx = nodes.length;
      nodes.push([mnx, mny, mnz, left, mxx, mxy, mxz, right]);
      return idx;
    }
    const root = build(0, triCount);
    return { nodes, root, order };
  }

  async function parseScene(buf) {
    notify('parse');
    const { json: gltf, bin } = parseGlb(buf);
    // materials and layers
    const materials = gltf.materials || [];
    matCount = Math.max(1, Math.min(32, materials.length));
    matA.fill(0); matB.fill(0);
    const textures = gltf.textures || [];
    for (let i = 0; i < matCount; i++) {
      const m = materials[i] || {};
      const pbr = m.pbrMetallicRoughness || {};
      const fac = pbr.baseColorFactor || [1, 1, 1, 1];
      const alb = pbr.baseColorTexture ? ((textures[pbr.baseColorTexture.index] || {}).source) : undefined;
      const nrm = m.normalTexture ? ((textures[m.normalTexture.index] || {}).source) : undefined;
      matA[i * 4] = alb === undefined ? -1 : alb;
      matA[i * 4 + 1] = nrm === undefined ? -1 : nrm;
      matA[i * 4 + 2] = fac[0]; matA[i * 4 + 3] = fac[1];
      matB[i * 4] = fac[2]; matB[i * 4 + 1] = fac[3] === undefined ? 1 : fac[3];
      matB[i * 4 + 2] = /^hair$/i.test(m.name || '') ? 1.0 : 0.0;
      matB[i * 4 + 3] = 0.0;
    }
    let triCount = 0;
    for (const mesh of gltf.meshes || []) for (const prim of mesh.primitives || []) {
      const pc = gltf.accessors[prim.attributes.POSITION].count;
      const ic = prim.indices !== undefined ? gltf.accessors[prim.indices].count : pc;
      triCount += Math.floor(ic / 3);
    }
    const pos = new Float32Array(triCount * 9);
    const nrm = new Float32Array(triCount * 9);
    const uv = new Float32Array(triCount * 6);
    const mat = new Float32Array(triCount);
    let ti = 0;
    for (let mi = 0; mi < (gltf.meshes || []).length; mi++) {
      const mesh = gltf.meshes[mi];
      for (const prim of mesh.primitives || []) {
        const P = readAccessor(gltf, bin, prim.attributes.POSITION);
        const N = prim.attributes.NORMAL !== undefined ? readAccessor(gltf, bin, prim.attributes.NORMAL) : null;
        const U = prim.attributes.TEXCOORD_0 !== undefined ? readAccessor(gltf, bin, prim.attributes.TEXCOORD_0) : null;
        const I = prim.indices !== undefined ? readAccessor(gltf, bin, prim.indices) : null;
        const matIdx = prim.material === undefined ? 0 : prim.material;
        const ic = I ? I.data.length : P.count;
        for (let k = 0; k + 2 < ic; k += 3) {
          for (let c = 0; c < 3; c++) {
            const vi = I ? I.data[k + c] : k + c;
            const po = ti * 9 + c * 3;
            pos[po] = P.data[vi * 3]; pos[po + 1] = P.data[vi * 3 + 1]; pos[po + 2] = P.data[vi * 3 + 2];
            if (N) { nrm[po] = N.data[vi * 3]; nrm[po + 1] = N.data[vi * 3 + 1]; nrm[po + 2] = N.data[vi * 3 + 2]; }
            const uo = ti * 6 + c * 2;
            if (U) { uv[uo] = U.data[vi * 2]; uv[uo + 1] = U.data[vi * 2 + 1]; }
          }
          mat[ti] = matIdx;
          ti++;
        }
      }
    }
    // BVH and ordered triangle texture (8 RGBA texels per triangle)
    const bvh = buildBvh(pos, nrm, uv, mat, triCount);
    triW = 1024;
    const triFloats = triCount * 32;
    const triH = Math.ceil(triFloats / (triW * 4));
    const triData = new Float32Array(triW * triH * 4);
    for (let idx = 0; idx < triCount; idx++) {
      const t = bvh.order[idx];
      const po = t * 9, no = t * 9, uo = t * 6;
      const base = idx * 32;
      const p0x = pos[po], p0y = pos[po + 1], p0z = pos[po + 2];
      const p1x = pos[po + 3], p1y = pos[po + 4], p1z = pos[po + 5];
      const p2x = pos[po + 6], p2y = pos[po + 7], p2z = pos[po + 8];
      const n0x = nrm[no], n0y = nrm[no + 1], n0z = nrm[no + 2];
      const n1x = nrm[no + 3], n1y = nrm[no + 4], n1z = nrm[no + 5];
      const n2x = nrm[no + 6], n2y = nrm[no + 7], n2z = nrm[no + 8];
      const u0 = uv[uo], v0 = uv[uo + 1], u1 = uv[uo + 2], v1 = uv[uo + 3], u2 = uv[uo + 4], v2 = uv[uo + 5];
      // tangent frame from UVs (same as rage-view render.rs tangent_frame)
      const e1x = p1x - p0x, e1y = p1y - p0y, e1z = p1z - p0z;
      const e2x = p2x - p0x, e2y = p2y - p0y, e2z = p2z - p0z;
      const du1 = u1 - u0, dv1 = v1 - v0, du2 = u2 - u0, dv2 = v2 - v0;
      const det = du1 * dv2 - du2 * dv1;
      let tx = 0, ty = 0, tz = 0, bx = 0, by = 0, bz = 0;
      if (Math.abs(det) > 1e-9) {
        const r = 1.0 / det;
        tx = (e1x * dv2 - e2x * dv1) * r; ty = (e1y * dv2 - e2y * dv1) * r; tz = (e1z * dv2 - e2z * dv1) * r;
        bx = (e2x * du1 - e1x * du2) * r; by = (e2y * du1 - e1y * du2) * r; bz = (e2z * du1 - e1z * du2) * r;
        const tl = Math.hypot(tx, ty, tz) || 1; tx /= tl; ty /= tl; tz /= tl;
        const bl = Math.hypot(bx, by, bz) || 1; bx /= bl; by /= bl; bz /= bl;
      } else {
        let ax = Math.abs(n2x) < 0.9 ? 1 : 0;
        tx = ax ? 1 : 0; ty = 0; tz = ax ? 0 : 1;
        bx = by = 0; bz = ax ? 1 : 0;
        if (ax) { ty = 0; tz = 0; } else { tx = 0; ty = 1; tz = 0; }
      }
      const w = (k, a, b, c, d) => { triData[base + k * 4] = a; triData[base + k * 4 + 1] = b; triData[base + k * 4 + 2] = c; triData[base + k * 4 + 3] = d; };
      w(0, p0x, p0y, p0z, n0x);
      w(1, n0y, n0z, u0, v0);
      w(2, p1x, p1y, p1z, n1x);
      w(3, n1y, n1z, u1, v1);
      w(4, p2x, p2y, p2z, n2x);
      w(5, n2y, n2z, u2, v2);
      w(6, mat[t], tx, ty, tz);
      w(7, bx, by, bz, 0);
    }
    triTex = uploadFloatTexture(triData, triW, triH);
    nodeW = 1024;
    const nodeFloats = bvh.nodes.length * 8;
    const nodeH = Math.ceil(nodeFloats / (nodeW * 4));
    const nodeData = new Float32Array(nodeW * nodeH * 4);
    for (let n = 0; n < bvh.nodes.length; n++) {
      const v = bvh.nodes[n];
      const o = n * 8;
      nodeData[o] = v[0]; nodeData[o + 1] = v[1]; nodeData[o + 2] = v[2]; nodeData[o + 3] = v[3];
      nodeData[o + 4] = v[4]; nodeData[o + 5] = v[5]; nodeData[o + 6] = v[6]; nodeData[o + 7] = v[7];
    }
    nodeTex = uploadFloatTexture(nodeData, nodeW, nodeH);
    rootIndex = bvh.root;
    notify('bvh', { triangles: triCount, nodes: bvh.nodes.length });
    // image array: every GLB image resized to imgSize square, RGBA8, mipmapped
    const images = gltf.images || [];
    const layers = Math.max(1, images.length);
    const maxLayers = gl.getParameter(gl.MAX_ARRAY_TEXTURE_LAYERS) || 256;
    if (layers > maxLayers) throw new Error('texture incident: too many layers ' + layers);
    // Full-size textures can be 4096x2048 (denim atlas 4096x1024): 1024 halved their detail. Use a
    // 2048 texture array (still bounded VRAM, ~0.6 GB for a character) when the source needs it.
    const buf8 = buf;
    let maxDim = 0;
    for (const img of images) {
      if (!img || img.bufferView === undefined) continue;
      const bv = gltf.bufferViews[img.bufferView];
      const bytes = new Uint8Array(buf8, bin.byteOffset + (bv.byteOffset || 0), bv.byteLength);
      let bmpSize = null;
      if (typeof Image !== 'undefined') {
        // PNG IHDR is at bytes 16..24; quick dimension probe avoids decoding twice.
        if (bytes.length > 24 && bytes[0] === 0x89 && bytes[1] === 0x50) {
          bmpSize = [(bytes[16] << 24) | (bytes[17] << 16) | (bytes[18] << 8) | bytes[19],
                     (bytes[20] << 24) | (bytes[21] << 16) | (bytes[22] << 8) | bytes[23]];
        }
      }
      if (bmpSize) maxDim = Math.max(maxDim, bmpSize[0], bmpSize[1]);
    }
    const maxTex = gl.getParameter(gl.MAX_TEXTURE_SIZE) || 2048;
    const size = Math.min(maxDim > 1024 ? 2048 : 1024, maxTex);
    imgSize = size;
    const levels = Math.floor(Math.log2(size)) + 1;
    imgTex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, imgTex);
    gl.texStorage3D(gl.TEXTURE_2D_ARRAY, levels, gl.RGBA8, size, size, layers);
    const cv = document.createElement('canvas'); cv.width = size; cv.height = size;
    const ctx = cv.getContext('2d');
    notify('upload-start', { layers, size });
    for (let li = 0; li < layers; li++) {
      const img = images[li];
      let bmp = null;
      if (img && img.bufferView !== undefined) {
        const bv = gltf.bufferViews[img.bufferView];
        const bytes = new Uint8Array(buf8, bin.byteOffset + (bv.byteOffset || 0), bv.byteLength);
        bmp = await createImageBitmap(new Blob([bytes], { type: img.mimeType || 'image/png' }));
      }
      ctx.clearRect(0, 0, size, size);
      if (bmp) { ctx.drawImage(bmp, 0, 0, size, size); if (bmp.close) bmp.close(); }
      gl.bindTexture(gl.TEXTURE_2D_ARRAY, imgTex);
      gl.texSubImage3D(gl.TEXTURE_2D_ARRAY, 0, 0, 0, li, size, size, 1, gl.RGBA, gl.UNSIGNED_BYTE, cv);
      notify('upload', { done: li + 1, total: layers, size });
    }
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_S, gl.REPEAT);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_WRAP_T, gl.REPEAT);
    gl.generateMipmap(gl.TEXTURE_2D_ARRAY);
    sceneVersion += 1;
    accKey = '';
    ready = true;
    notify('ready', { images: layers, size, triangles: triCount });
    return true;
  }

  async function setScene(buffer) {
    if (!rayProg) { notify('compile'); await initPrograms(); notify('compiled'); }
    pendingLoad = parseScene(buffer);
    return pendingLoad;
  }

  function drawFullscreen() {
    gl.bindVertexArray(vao);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  function setSettings(s) {
    if (!s) return;
    settings.bounces = Math.max(0, Math.min(16, Math.round(Number(s.bounces ?? settings.bounces))));
    settings.spp = Math.max(1, Math.min(2, Number(s.spp ?? settings.spp)));
    settings.shadows = s.shadows !== undefined ? !!s.shadows : settings.shadows;
    settings.scale = Math.max(0.25, Math.min(1, Number(s.render_scale ?? s.scale ?? settings.scale)));
    settings.upscaler = (s.upscaler || settings.upscaler) === 'linear' ? 'linear' : 'fsr';
  }

  function setTraceUniforms(u, iw, ih, c, outW, outH, seed) {
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, triTex); gl.uniform1i(u.uTri, 0);
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, nodeTex); gl.uniform1i(u.uNodes, 1);
    gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D_ARRAY, imgTex); gl.uniform1i(u.uImg, 2);
    gl.uniform1i(u.uTriW, triW);
    gl.uniform1i(u.uNodeW, nodeW);
    gl.uniform1i(u.uRoot, rootIndex);
    gl.uniform1i(u.uInternalW, iw);
    gl.uniform1i(u.uInternalH, ih);
    gl.uniform1i(u.uSamples, settings.spp);
    gl.uniform1i(u.uMaxBounces, settings.bounces);
    gl.uniform1i(u.uShadows, settings.shadows ? 1 : 0);
    gl.uniform1i(u.uSeed, seed);
    gl.uniform3fv(u.uCamPos, c.eye);
    gl.uniform3fv(u.uCamFwd, c.fwd);
    gl.uniform3fv(u.uCamRight, c.right);
    gl.uniform3fv(u.uCamUp, c.up);
    gl.uniform1f(u.uTanHalfFov, Math.tan(c.fov * 0.5));
    gl.uniform1f(u.uAspect, outW / outH);
    gl.uniform4fv(u.uMatA, matA);
    gl.uniform4fv(u.uMatB, matB);
    gl.uniform1i(u.uMatCount, matCount);
    gl.uniform3fv(u.uSunDir, sceneLight.sunDir);
    gl.uniform3fv(u.uSunColor, sceneLight.sunColor);
    gl.uniform3fv(u.uAmbient, sceneLight.ambient);
    gl.uniform3fv(u.uBackground, sceneLight.background);
  }

  function render(camera, outW, outH) {
    if (!ready || !rayProg) return false;
    outW = Math.max(2, Math.min(2048, Math.round(outW)));
    outH = Math.max(2, Math.min(2048, Math.round(outH)));
    if (canvas.width !== outW || canvas.height !== outH) { canvas.width = outW; canvas.height = outH; }
    const iw = Math.max(1, Math.round(outW * settings.scale));
    const ih = Math.max(1, Math.round(outH * settings.scale));
    if (!rtTarget || rtTarget.w !== iw || rtTarget.h !== ih) {
      if (rtTarget) { gl.deleteFramebuffer(rtTarget.fbo); gl.deleteTexture(rtTarget.tex); }
      rtTarget = makeTarget(iw, ih);
    }
    if (!gbufTarget || gbufTarget.w !== iw || gbufTarget.h !== ih) {
      deleteTarget(gbufTarget); deleteTarget(accTarget); deleteTarget(irrA); deleteTarget(irrB);
      gbufTarget = makeMultiFloatTarget(iw, ih, 2);
      accTarget = makeMultiFloatTarget(iw, ih, 2);
      irrA = makeFloatTarget(iw, ih);
      irrB = makeFloatTarget(iw, ih);
      accCount = 0; accSeed = 0; accKey = '';
    }
    const c = camera;
    const key = [sceneVersion, c.eye.join(','), c.fwd.join(','), c.right.join(','), c.up.join(','), c.fov, outW, outH,
                 settings.bounces, settings.spp, settings.shadows ? 1 : 0, settings.scale].join('|');
    gl.disable(gl.DEPTH_TEST);
    if (key !== accKey) {
      accKey = key; accCount = 0; accSeed = 0;
      gl.bindFramebuffer(gl.FRAMEBUFFER, accTarget.fbo);
      gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      // Primary G-buffer: smooth geometric normal + linear hit distance + linear albedo.
      gl.bindFramebuffer(gl.FRAMEBUFFER, gbufTarget.fbo);
      gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
      gl.viewport(0, 0, iw, ih);
      gl.disable(gl.BLEND);
      gl.useProgram(gbufProg);
      setTraceUniforms(gbufU, iw, ih, c, outW, outH, 0);
      drawFullscreen();
    }
    // Ray pass: additive accumulation of linear radiance and radiance^2 for SVGF moments.
    gl.bindFramebuffer(gl.FRAMEBUFFER, accTarget.fbo);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
    gl.viewport(0, 0, iw, ih);
    gl.enable(gl.BLEND);
    gl.blendEquation(gl.FUNC_ADD);
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.useProgram(rayProg);
    setTraceUniforms(rayU, iw, ih, c, outW, outH, accSeed);
    drawFullscreen();
    gl.disable(gl.BLEND);
    accCount += settings.spp * settings.spp;
    accSeed += 1;

    // Demodulate accumulated radiance by primary albedo into irradiance + luminance variance.
    gl.bindFramebuffer(gl.FRAMEBUFFER, irrA.fbo);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0]);
    gl.viewport(0, 0, iw, ih);
    gl.useProgram(demodProg);
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, accTarget.textures[0]); gl.uniform1i(demodU.uAcc, 0);
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, accTarget.textures[1]); gl.uniform1i(demodU.uAccSq, 1);
    gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, gbufTarget.textures[1]); gl.uniform1i(demodU.uAlbedo, 2);
    gl.uniform1f(demodU.uCount, Math.max(1, accCount));
    drawFullscreen();

    // Three a-trous wavelet passes (steps 1, 2, 4) with normal/depth/variance edge stopping.
    let src = irrA, dst = irrB;
    gl.useProgram(atrousProg);
    gl.uniform2f(atrousU.uTexel, 1.0 / iw, 1.0 / ih);
    for (let step = 1; step <= 4; step *= 2) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, dst.fbo);
      gl.drawBuffers([gl.COLOR_ATTACHMENT0]);
      gl.viewport(0, 0, iw, ih);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, src.tex); gl.uniform1i(atrousU.uIrr, 0);
      gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, gbufTarget.textures[0]); gl.uniform1i(atrousU.uNormalDepth, 1);
      gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, gbufTarget.textures[1]); gl.uniform1i(atrousU.uAlbedo, 2);
      gl.uniform1i(atrousU.uStep, step);
      drawFullscreen();
      const tmp = src; src = dst; dst = tmp;
    }

    // Resolve: reapply albedo and ACES/gamma into the LDR internal target.
    gl.bindFramebuffer(gl.FRAMEBUFFER, rtTarget.fbo);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0]);
    gl.viewport(0, 0, iw, ih);
    gl.useProgram(ldrProg);
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, src.tex); gl.uniform1i(ldrU.uIrr, 0);
    gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, gbufTarget.textures[1]); gl.uniform1i(ldrU.uAlbedo, 1);
    gl.uniform3fv(ldrU.uBackground, sceneLight.background);
    drawFullscreen();

    // Upscale to the visible canvas: linear or FSR EASU + RCAS from the internal target.
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, outW, outH);
    if (settings.upscaler === 'fsr' && settings.scale < 0.999) {
      if (!upTarget || upTarget.w !== outW || upTarget.h !== outH) {
        if (upTarget) { gl.deleteFramebuffer(upTarget.fbo); gl.deleteTexture(upTarget.tex); }
        upTarget = makeTarget(outW, outH);
      }
      gl.bindFramebuffer(gl.FRAMEBUFFER, upTarget.fbo);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(easuProg);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, rtTarget.tex); gl.uniform1i(easuU.colorTexture, 0);
      gl.uniform1f(easuU.sharpness, 0.2);
      gl.uniform2f(easuU.inputViewport, iw, ih);
      gl.uniform2f(easuU.inputResolution, iw, ih);
      gl.uniform2f(easuU.outputResolution, outW, outH);
      drawFullscreen();
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, outW, outH);
      gl.useProgram(rcasProg);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, upTarget.tex); gl.uniform1i(rcasU.colorTexture, 0);
      gl.uniform1f(rcasU.sharpness, 0.2);
      gl.uniform2f(rcasU.inputViewport, outW, outH);
      gl.uniform2f(rcasU.inputResolution, outW, outH);
      gl.uniform2f(rcasU.outputResolution, outW, outH);
      drawFullscreen();
    } else {
      gl.useProgram(linearProg);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, rtTarget.tex); gl.uniform1i(linearU.colorTexture, 0);
      drawFullscreen();
    }
    return true;
  }

  function exportPNG() {
    return canvas.toDataURL('image/png');
  }

  return { setScene, setSettings, render, exportPNG, isReady: () => ready,
           samples: () => accCount, maxSamples: MAX_SAMPLES, needsMore: () => ready && accCount < MAX_SAMPLES,
           canAccumulate, gl };
}
