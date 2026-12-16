#version 300 es
precision highp float;
precision highp sampler2D;
#define USE_RCAS 1

//--- FSR (FidelityFX Super Resolution) Implementation ---
// Implements both EASU (Edge-Adaptive Spatial Upsampling) and RCAS (Robust Contrast Adaptive Sharpening)
// Based on AMD's FidelityFX Super Resolution algorithm

//--- Inputs & Outputs --------------------------------
in vec2 uv;
uniform sampler2D colorTexture;
uniform float sharpness;
uniform vec2 inputViewport;    // Input viewport size in pixels (e.g. vec2(512.0, 512.0))
uniform vec2 inputResolution;  // Input texture resolution in pixels (e.g. vec2(512.0, 512.0))
uniform vec2 outputResolution; // Output resolution in pixels (e.g. vec2(1024.0, 1024.0))
out vec4 fragColor;

//--- Configuration defines ---
// Uncomment to enable specific features:
// #define USE_RCAS           // Use RCAS sharpening instead of EASU upscaling
// #define FSR_RCAS_DENOISE   // Enable denoising in RCAS
// #define FSR_RCAS_LIMIT 0.25 // RCAS sharpening limit

#ifndef FSR_RCAS_LIMIT
#define FSR_RCAS_LIMIT 0.25
#endif

//--- RCAS (Robust Contrast Adaptive Sharpening) Implementation ---

// Load pixel at integer position p (in pixel space), normalized internally
vec3 FsrRcasLoadF(vec2 p) {
    return texture(colorTexture, p / inputResolution).rgb;
}

// Convert sharpness parameter to linear contrast value
void FsrRcasCon(out float con, float sharpness) {
    con = exp2(-sharpness);
}

// 3×3 neighborhood sharpening filter
vec3 FsrRcasF(vec2 ip, float con) {
    // ip should be pixel coordinates in [0..width), [0..height)
    vec2 sp = floor(ip);
    
    // Sample 3x3 neighborhood
    vec3 b = FsrRcasLoadF(sp + vec2( 0, -1)); // top
    vec3 d = FsrRcasLoadF(sp + vec2(-1,  0)); // left
    vec3 e = FsrRcasLoadF(sp           );      // center
    vec3 f = FsrRcasLoadF(sp + vec2( 1,  0)); // right
    vec3 h = FsrRcasLoadF(sp + vec2( 0,  1)); // bottom

    // Compute luminance for each sample (approximated)
    float bL = b.g + 0.5 * (b.r + b.b);
    float dL = d.g + 0.5 * (d.r + d.b);
    float eL = e.g + 0.5 * (e.r + e.b);
    float fL = f.g + 0.5 * (f.r + f.b);
    float hL = h.g + 0.5 * (h.r + h.b);

    // Compute noise factor for edge-aware sharpening
    float nz = 0.25 * (bL + dL + fL + hL) - eL;
    nz = clamp(
        abs(nz) / (
            max(max(bL, dL), max(eL, max(fL, hL))) -
            min(min(bL, dL), min(eL, min(fL, hL)))
        ),
        0.0, 1.0
    );
    nz = 1.0 - 0.5 * nz;

    // Find min/max of cross-shaped neighborhood
    vec3 mn4 = min(b, min(f, h));
    vec3 mx4 = max(b, max(f, h));

    // Compute sharpening lobe limits to prevent over-sharpening
    vec2 peakC = vec2(1.0, -4.0);
    vec3 hitMin = mn4 / (4.0 * mx4);
    vec3 hitMax = (peakC.x - mx4) / (4.0 * mn4 + peakC.y);
    vec3 lobeRGB = max(-hitMin, hitMax);
    float lobe = max(
        -FSR_RCAS_LIMIT,
        min(max(lobeRGB.r, max(lobeRGB.g, lobeRGB.b)), 0.0)
    ) * con;

    #ifdef FSR_RCAS_DENOISE
    lobe *= nz;
    #endif

    // Apply sharpening and renormalize
    return (lobe * (b + d + h + f) + e) / (4.0 * lobe + 1.0);
}

// Main RCAS function with configurable sharpness
vec4 RCAS(vec2 uv, float sharpness) {
    float con;
    FsrRcasCon(con, sharpness);
    // Convert UV coordinates to pixel coordinates
    vec2 ip = uv * inputResolution;
    vec3 outRgb = FsrRcasF(ip, con);
    return vec4(outRgb, 1.0);
}

// RCAS with default sharpness
vec4 RCAS(vec2 uv) {
    return RCAS(uv, 0.2);
}

//--- EASU (Edge-Adaptive Spatial Upsampling) Implementation ---

// Sample function for EASU (clamped to avoid artifacts)
vec3 FsrEasuCF(vec2 p) {
    return texture(colorTexture, clamp(p, vec2(0.0), vec2(1.0))).rgb;
}

// Compute EASU constants for coordinate mapping
void FsrEasuCon(
    out vec4 con0, out vec4 con1, out vec4 con2, out vec4 con3,
    vec2 inputViewportInPixels,
    vec2 inputSizeInPixels,
    vec2 outputSizeInPixels
) {
    // Map output position to input viewport position
    con0 = vec4(
        inputViewportInPixels.x / outputSizeInPixels.x,
        inputViewportInPixels.y / outputSizeInPixels.y,
        0.5 * inputViewportInPixels.x / outputSizeInPixels.x - 0.5,
        0.5 * inputViewportInPixels.y / outputSizeInPixels.y - 0.5
    );
    
    // Viewport to normalized texture space conversion
    con1 = vec4(1.0, 1.0, 1.0, -1.0) / inputSizeInPixels.xyxy;
    
    // Offsets for the sample pattern
    con2 = vec4(-1.0, 2.0, 1.0, 2.0) / inputSizeInPixels.xyxy;
    con3 = vec4(0.0, 4.0, 0.0, 0.0) / inputSizeInPixels.xyxy;
}

// Apply filtering for a single tap in EASU
void FsrEasuTapF(
    inout vec3 aC,  // Accumulated color
    inout float aW, // Accumulated weight
    vec2 off,       // Pixel offset from resolve position
    vec2 dir,       // Gradient direction
    vec2 len,       // Length factors for anisotropic filtering
    float lob,      // Negative lobe strength
    float clp,      // Clipping point
    vec3 c          // Tap color
) {
    // Rotate offset by gradient direction
    vec2 v = vec2(dot(off, dir), dot(off, vec2(-dir.y, dir.x)));
    // Apply anisotropic scaling
    v *= len;
    // Compute clipped distance squared
    float d2 = min(dot(v, v), clp);
    // Lanczos2-like weight computation
    float wB = 0.4 * d2 - 1.0;
    float wA = lob * d2 - 1.0;
    wB = 1.5625 * wB * wB - 0.5625;
    wA = wA * wA;
    float w = wB * wA;
    // Accumulate weighted color
    aC += c * w;
    aW += w;
}

// Accumulate gradient direction and anisotropy information
void FsrEasuSetF(
    inout vec2 dir, inout float len,
    float w,
    float lA, float lB, float lC, float lD, float lE
) {
    // Compute horizontal gradient information
    float lenX = max(abs(lD - lC), abs(lC - lB));
    float dirX = lD - lB;
    dir.x += dirX * w;
    lenX = clamp(abs(dirX) / lenX, 0.0, 1.0);
    lenX *= lenX;
    len += lenX * w;
    
    // Compute vertical gradient information
    float lenY = max(abs(lE - lC), abs(lC - lA));
    float dirY = lE - lA;
    dir.y += dirY * w;
    lenY = clamp(abs(dirY) / lenY, 0.0, 1.0);
    lenY *= lenY;
    len += lenY * w;
}

// Main EASU upscaling function using 12-tap kernel
void FsrEasuF(
    out vec3 pix,
    vec2 ip,    // Integer pixel position in output
    vec4 con0, vec4 con1, vec4 con2, vec4 con3
) {
    // Map output position to input space
    vec2 pp = ip * con0.xy + con0.zw;
    vec2 fp = floor(pp);
    pp -= fp; // Subpixel offset
    
    // Base position in normalized input space
    vec2 p0 = fp * con1.xy + con1.zw;
    vec2 p1 = p0 + con2.xy;
    vec2 p2 = p0 + con2.zw;
    vec2 p3 = p0 + con3.xy;
    
    // Sample 12-tap neighborhood with offsets
    vec4 off = vec4(-0.5, 0.5, -0.5, 0.5) * con1.xxyy;
    
    // Sample colors and compute luminance
    vec3 bC = FsrEasuCF(p0 + off.xw); float bL = bC.g + 0.5 * (bC.r + bC.b);
    vec3 cC = FsrEasuCF(p0 + off.yw); float cL = cC.g + 0.5 * (cC.r + cC.b);
    vec3 iC = FsrEasuCF(p1 + off.xw); float iL = iC.g + 0.5 * (iC.r + iC.b);
    vec3 jC = FsrEasuCF(p1 + off.yw); float jL = jC.g + 0.5 * (jC.r + jC.b);
    vec3 fC = FsrEasuCF(p1 + off.yz); float fL = fC.g + 0.5 * (fC.r + fC.b);
    vec3 eC = FsrEasuCF(p1 + off.xz); float eL = eC.g + 0.5 * (eC.r + eC.b);
    vec3 kC = FsrEasuCF(p2 + off.xw); float kL = kC.g + 0.5 * (kC.r + kC.b);
    vec3 lC = FsrEasuCF(p2 + off.yw); float lL = lC.g + 0.5 * (lC.r + lC.b);
    vec3 hC = FsrEasuCF(p2 + off.yz); float hL = hC.g + 0.5 * (hC.r + hC.b);
    vec3 gC = FsrEasuCF(p2 + off.xz); float gL = gC.g + 0.5 * (gC.r + gC.b);
    vec3 oC = FsrEasuCF(p3 + off.yz); float oL = oC.g + 0.5 * (oC.r + oC.b);
    vec3 nC = FsrEasuCF(p3 + off.xz); float nL = nC.g + 0.5 * (nC.r + nC.b);
    
    // Accumulate gradient direction and length
    vec2 dir = vec2(0.0);
    float lenVal = 0.0;
    FsrEasuSetF(dir, lenVal, (1.0 - pp.x) * (1.0 - pp.y), bL, eL, fL, gL, jL);
    FsrEasuSetF(dir, lenVal, pp.x * (1.0 - pp.y), cL, fL, gL, hL, kL);
    FsrEasuSetF(dir, lenVal, (1.0 - pp.x) * pp.y, fL, iL, jL, kL, nL);
    FsrEasuSetF(dir, lenVal, pp.x * pp.y, gL, jL, kL, lL, oL);
    
    // Normalize direction vector
    vec2 dir2 = dir * dir;
    float dirR = dir2.x + dir2.y;
    bool zro = dirR < (1.0 / 32768.0);
    dirR = inversesqrt(dirR);
    dirR = zro ? 1.0 : dirR;
    dir.x = zro ? 1.0 : dir.x;
    dir *= vec2(dirR);
    
    // Compute anisotropic length and lobe parameters
    lenVal = lenVal * 0.5;
    lenVal *= lenVal;
    float stretch = dot(dir, dir) / (max(abs(dir.x), abs(dir.y)));
    vec2 len2 = vec2(1.0 + (stretch - 1.0) * lenVal, 1.0 - 0.5 * lenVal);
    float lob = 0.5 - 0.29 * lenVal;
    float clp = 1.0 / lob;
    
    // Compute min/max for clamping
    vec3 min4 = min(min(fC, gC), min(jC, kC));
    vec3 max4 = max(max(fC, gC), max(jC, kC));
    
    // Apply all 12 taps with proper weighting
    vec3 aC = vec3(0.0);
    float aW = 0.0;
    FsrEasuTapF(aC, aW, vec2(0.0, -1.0) - pp, dir, len2, lob, clp, bC);
    FsrEasuTapF(aC, aW, vec2(1.0, -1.0) - pp, dir, len2, lob, clp, cC);
    FsrEasuTapF(aC, aW, vec2(-1.0, 1.0) - pp, dir, len2, lob, clp, iC);
    FsrEasuTapF(aC, aW, vec2(0.0, 1.0) - pp, dir, len2, lob, clp, jC);
    FsrEasuTapF(aC, aW, vec2(0.0, 0.0) - pp, dir, len2, lob, clp, fC);
    FsrEasuTapF(aC, aW, vec2(-1.0, 0.0) - pp, dir, len2, lob, clp, eC);
    FsrEasuTapF(aC, aW, vec2(1.0, 1.0) - pp, dir, len2, lob, clp, kC);
    FsrEasuTapF(aC, aW, vec2(2.0, 1.0) - pp, dir, len2, lob, clp, lC);
    FsrEasuTapF(aC, aW, vec2(2.0, 0.0) - pp, dir, len2, lob, clp, hC);
    FsrEasuTapF(aC, aW, vec2(1.0, 0.0) - pp, dir, len2, lob, clp, gC);
    FsrEasuTapF(aC, aW, vec2(1.0, 2.0) - pp, dir, len2, lob, clp, oC);
    FsrEasuTapF(aC, aW, vec2(0.0, 2.0) - pp, dir, len2, lob, clp, nC);
    
    // Normalize and clamp result
    pix = min(max4, max(min4, aC / aW));
}

// Main EASU upscaling interface
vec4 EASU(vec2 uv) {
    vec4 con0, con1, con2, con3;
    // Use the uniform values for flexibility
    FsrEasuCon(con0, con1, con2, con3, inputViewport, inputResolution, outputResolution);
    vec3 c;
    // Convert normalized UV to output pixel coordinates
    FsrEasuF(c, uv * outputResolution, con0, con1, con2, con3);
    return vec4(c, 1.0);
}

//--- Main Function ---
void main() {
    #ifdef USE_RCAS
        fragColor = RCAS(uv, sharpness);
    #else
        fragColor = EASU(uv);
    #endif
}
