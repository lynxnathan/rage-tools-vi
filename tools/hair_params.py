#!/usr/bin/env python3
"""Resolve the game's hair parameter-set ramps (hair_tables.json) into the
constants the viewer's game hair shader (hair_game) takes at mid-strand:
g0 (roughness), e (fill of the unlit side), profile and y = 0.5 + 0.4 profile.
"""
import json, os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HAIR_TABLES = os.path.join(ROOT, 'cache/sixng-work/index/hair_tables.json')
DEFAULT_HAIR_PARAM_SET = 'f9d4f535'  # Long_HighGloss_000
DEFAULT_SLOT_PARAM_SETS = {
    'hair': 'f9d4f535',  # Long_HighGloss_000
    'brows': '1ea39f62',  # Eyebrows_MidGloss_000
    'lashes': 'bb3894c0',  # Eyelashes_HighGloss_002
}
_FALLBACK = {'g0': 0.328, 'e': 1.0, 'profile': 0.9, 'y': 0.86}


def curve(pairs, x):
    """The ten-point three-Bezier ramp at x (0 root, 1 tip)."""
    x = max(0.0, min(1.0, float(x)))
    if not pairs:
        return 1.0
    p = lambda i: pairs[min(i, len(pairs) - 1)]
    def bez(a, b, d, e, t):
        u = 1.0 - t
        return u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * d + t * t * t * e
    for s in range(3):
        p0, p1, p2, p3 = p(3 * s), p(3 * s + 1), p(3 * s + 2), p(3 * s + 3)
        if x > p3[0] and s < 2 and p(3 * s + 6)[0] > p3[0]:
            continue
        lo, hi = 0.0, 1.0
        for _ in range(24):
            m = 0.5 * (lo + hi)
            if bez(p0[0], p1[0], p2[0], p3[0], m) < x:
                lo = m
            else:
                hi = m
        return bez(p0[1], p1[1], p2[1], p3[1], 0.5 * (lo + hi))
    return pairs[-1][1]


def param_ramp_at(ramp, t):
    """ParamRamp::at(t) = [Roughness*curveB, Translucency*curveC, BinormalRoughness*curveD, Thickness*curveA]."""
    return [
        float(ramp.get('Roughness', 1.0)) * curve(ramp.get('RoughnessCurve'), t),
        float(ramp.get('Translucency', 1.0)) * curve(ramp.get('TranslucencyCurve'), t),
        float(ramp.get('BinormalRoughness', 0.9)) * curve(ramp.get('BinormalRoughnessCurve'), t),
        float(ramp.get('Thickness', 0.00025)) * curve(ramp.get('ThicknessCurve'), t),
    ]


def shader_params(param_set=DEFAULT_HAIR_PARAM_SET, tables_path=HAIR_TABLES, t=0.5):
    """The game hair shader's constants for a parameter set at mid-strand.

    Uses the parameter set's four variant materials; averages the ramps at t.
    Returns g0, e (fill), profile, y = 0.5 + 0.4 profile, plus raw ramp values.
    Falls back to Long_HighGloss_000 stand-ins if the table is absent.
    """
    out = dict(_FALLBACK)
    out.update({'param_set': param_set, 'ramp': 'fallback', 'thickness': 0.00025})
    try:
        ht = json.load(open(tables_path))
    except Exception:
        return out
    psets = ht.get('parameter_sets', {})
    ps = None
    for name, v in psets.items():
        if v.get('hash') == param_set:
            ps = v
            out['ramp'] = name
            break
    if not ps:
        return out
    ramps = ht.get('parameter_ramps', {})
    vals = [param_ramp_at(ramps[m], t) for m in ps.get('materials', []) if m in ramps]
    if not vals:
        return out
    avg = [sum(v[i] for v in vals) / len(vals) for i in range(4)]
    g0 = max(0.0, min(1.0, avg[0]))
    e = max(0.0, min(1.0, avg[1]))
    profile = max(0.0, min(1.0, avg[2]))
    out.update({'g0': round(g0, 6), 'e': round(e, 6), 'profile': round(profile, 6),
                'y': round(0.5 + 0.4 * profile, 6), 'thickness': avg[3],
                'roughness_raw': avg[0], 'translucency_raw': avg[1], 'profile_raw': avg[2]})
    return out


def hair_shader_payload():
    """The current hair shader constants sent to the browser."""
    return shader_params(DEFAULT_HAIR_PARAM_SET)
