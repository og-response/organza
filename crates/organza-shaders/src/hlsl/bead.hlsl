struct Fill {
    float4 pos : SV_Position;
    float2 at : LOC0;
    nointerpolation float4 box : LOC1;
    nointerpolation float4 moment : LOC2;
    nointerpolation float4 params : LOC3;
    nointerpolation float4 color0_ : LOC4;
    nointerpolation float4 color1_ : LOC5;
    nointerpolation float4 color2_ : LOC6;
    nointerpolation float4 color3_ : LOC7;
    nointerpolation float4 cut : LOC8;
    nointerpolation float opacity : LOC9;
};

static const float PI = 3.1415927;
static const float TAU = 6.2831855;

struct FragmentInput_fill {
    float2 at : LOC0;
    nointerpolation float4 box : LOC1;
    nointerpolation float4 moment : LOC2;
    nointerpolation float4 params : LOC3;
    nointerpolation float4 color0_ : LOC4;
    nointerpolation float4 color1_ : LOC5;
    nointerpolation float4 color2_ : LOC6;
    nointerpolation float4 color3_ : LOC7;
    nointerpolation float4 cut : LOC8;
    nointerpolation float opacity : LOC9;
    float4 pos : SV_Position;
};

float2 turned(float2 p, float angle)
{
    float s = sin(angle);
    float c = cos(angle);
    return float2(((p.x * c) - (p.y * s)), ((p.x * s) + (p.y * c)));
}

int2 naga_f2i32(float2 value) {
    return int2(clamp(value, -2147483600.0, 2147483500.0));
}

uint stirred(float2 cell)
{
    uint bits = (uint)0;

    uint2 at_1 = uint2(naga_f2i32(cell));
    bits = (((at_1.x * 2748931179u) + (at_1.y * 1603150295u)) + 745650255u);
    uint _e13 = bits;
    uint _e14 = bits;
    bits = ((_e13 ^ (_e14 >> 15u)) * 3786707837u);
    uint _e20 = bits;
    uint _e21 = bits;
    bits = ((_e20 ^ (_e21 >> 13u)) * 2043007651u);
    uint _e27 = bits;
    uint _e28 = bits;
    return (_e27 ^ (_e28 >> 16u));
}

float chance(float2 cell_1)
{
    const uint _e1 = stirred(cell_1);
    return (float((_e1 >> 8u)) / 16777216.0);
}

float2 chances(float2 cell_2)
{
    const uint _e1 = stirred(cell_2);
    return (float2(float((_e1 & 65535u)), float((_e1 >> 16u))) / (65536.0).xx);
}

float slope(float2 cell_3, float2 from_corner)
{
    const float _e2 = chance(cell_3);
    float angle_1 = (_e2 * TAU);
    return dot(float2(cos(angle_1), sin(angle_1)), from_corner);
}

float noise_(float2 p_1)
{
    float2 cell_4 = floor(p_1);
    float2 q = (p_1 - cell_4);
    float2 w = (((q * q) * q) * ((q * ((q * 6.0) - (15.0).xx)) + (10.0).xx));
    const float _e15 = slope(cell_4, q);
    const float _e24 = slope((cell_4 + float2(1.0, 0.0)), (q - float2(1.0, 0.0)));
    float top = lerp(_e15, _e24, w.x);
    const float _e35 = slope((cell_4 + float2(0.0, 1.0)), (q - float2(0.0, 1.0)));
    const float _e42 = slope((cell_4 + (1.0).xx), (q - (1.0).xx));
    float low = lerp(_e35, _e42, w.x);
    return (lerp(top, low, w.y) * 1.5);
}

float4 blend(float4 a, float4 b, float t)
{
    float w_1 = saturate(t);
    return float4(sqrt(lerp((a.xyz * a.xyz), (b.xyz * b.xyz), w_1)), lerp(a.w, b.w, w_1));
}

float4 palette(Fill f_1, float t_1)
{
    float at_2 = (saturate(t_1) * 3.0);
    const float4 _e10 = blend(f_1.color0_, f_1.color1_, smoothstep(0.0, 1.0, at_2));
    const float4 _e15 = blend(_e10, f_1.color2_, smoothstep(1.0, 2.0, at_2));
    const float4 _e20 = blend(_e15, f_1.color3_, smoothstep(2.0, 3.0, at_2));
    return _e20;
}

float3 lit_(float3 base, float3 light)
{
    return ((1.0).xxx - (((1.0).xxx - saturate(base)) * exp(-(light))));
}

float coverage(Fill f_2, float2 right, float2 down)
{
    float across_edge = (float)0;
    float2 on_axis = (float2)0;
    float2 across = (float2)0;
    bool local = (bool)0;

    float2 half_ = (0.5 * f_2.box.xy);
    float2 q_1 = ((abs((f_2.at - half_)) - half_) + (f_2.box.z).xx);
    float edge = ((length(max(q_1, (0.0).xx)) + min(max(q_1.x, q_1.y), 0.0)) - f_2.box.z);
    across_edge = f_2.box.w;
    on_axis = f_2.box.ww;
    if ((f_2.box.w <= 0.0)) {
        across = ((q_1.x > q_1.y) ? float2(1.0, 0.0) : float2(0.0, 1.0));
        if ((q_1.x > 0.0)) {
            local = (q_1.y > 0.0);
        } else {
            local = false;
        }
        bool _e58 = local;
        if (_e58) {
            across = normalize(q_1);
        }
        float2 _e60 = across;
        across = (_e60 * ((f_2.at >= half_) ? (1.0).xx : (-1.0).xx));
        float2 _e69 = across;
        float2 _e71 = across;
        across_edge = (1.0 / max(length(float2(dot(_e69, right), dot(_e71, down))), 1e-6));
        on_axis = ((1.0).xx / max(float2(length(float2(right.x, down.x)), length(float2(right.y, down.y))), (1e-6).xx));
    }
    float2 _e103 = on_axis;
    float2 cut_1 = saturate(((min((f_2.at - f_2.cut.xy), (f_2.cut.zw - f_2.at)) * _e103) + (0.5).xx));
    float _e109 = across_edge;
    return ((saturate((0.5 - (edge * _e109))) * cut_1.x) * cut_1.y);
}

float4 paint(Fill f_3)
{
    float3 ink = (float3)0;

    float t_2 = f_3.moment.x;
    float loud = clamp(f_3.params.y, 0.0, 1.5);
    float half_1 = ((0.5 * min(f_3.box.x, f_3.box.y)) * max(f_3.params.x, 0.01));
    float2 p_2 = ((f_3.at - (0.5 * f_3.box.xy)) / (half_1).xx);
    float far = length(p_2);
    float2 way = (p_2 / (max(far, 0.0001)).xx);
    const float _e40 = noise_(((way * 0.75) + float2((t_2 * 0.5), 3.1)));
    const float _e49 = noise_(((way * 1.5) + float2(7.7, (-(t_2) * 0.8))));
    float wave = (_e40 + (0.35 * _e49));
    float edge_1 = (0.6 * ((1.0 + (0.11 * loud)) + ((0.05 + (0.16 * loud)) * wave)));
    float inside = (far / edge_1);
    float2 lens = ((p_2 / (edge_1).xx) * (1.0 - (0.38 * sqrt(max((1.0 - (inside * inside)), 0.0)))));
    const float2 _e86 = turned(lens, ((f_3.params.w * (1.0 - inside)) * 2.6));
    float2 q_2 = ((_e86 * 0.62) + float2(0.0, (t_2 * 0.13)));
    const float _e99 = noise_((q_2 + float2((t_2 * 0.23), 1.7)));
    const float _e106 = noise_((q_2 + float2(5.2, (-(t_2) * 0.2))));
    float2 fold = float2(_e99, _e106);
    const float _e119 = noise_((((q_2 * 0.8) + (fold * 0.9)) + float2((-(t_2) * 0.14), 9.4)));
    const float _e130 = noise_((((q_2 * 1.1) - (fold * 1.1)) + float2(3.3, (t_2 * 0.17))));
    const float4 _e138 = palette(f_3, ((0.42 + (0.8 * _e119)) + (0.3 * _e130)));
    ink = _e138.xyz;
    float3 _e141 = ink;
    const float3 _e157 = lit_(_e141, (((lerp(f_3.color2_.xyz, f_3.color3_.xyz, 0.5) * loud) * 0.55) * exp(((-(inside) * inside) * 3.0))));
    ink = _e157;
    float3 n = float3((p_2 / (edge_1).xx), sqrt(max((1.0 - (inside * inside)), 0.0)));
    float3 light_1 = float3(-0.4478998, -0.64696634, 0.6171064);
    float facing = dot(n, light_1);
    float3 _e172 = ink;
    ink = (_e172 * (0.62 + (0.45 * smoothstep(-0.6, 0.9, facing))));
    float rim = pow((1.0 - n.z), 3.0);
    float3 _e186 = ink;
    const float3 _e202 = lit_(_e186, ((lerp(f_3.color2_.xyz, f_3.color3_.xyz, 0.5) * rim) * (0.35 + (0.9 * smoothstep(0.2, -0.9, facing)))));
    ink = _e202;
    float shine = ((pow(max(facing, 0.0), 26.0) * 0.55) + (pow(max(facing, 0.0), 160.0) * 0.7));
    float3 _e216 = ink;
    const float3 _e218 = lit_(_e216, (shine).xxx);
    ink = _e218;
    float soft = (1.0 / max((half_1 * f_3.box.w), 1.0));
    float body = saturate((0.5 + ((edge_1 - far) / soft)));
    float out_ = max((far - edge_1), 0.0);
    float glow = ((exp((-(out_) * (9.0 - (3.5 * min(loud, 1.0))))) * (0.16 + (0.42 * min(loud, 1.0)))) * smoothstep(1.0, 0.72, far));
    const float _e262 = noise_(((way * 0.9) + ((t_2 * 0.3)).xx));
    const float4 _e267 = blend(f_3.color1_, f_3.color2_, (0.5 + (0.5 * _e262)));
    float3 halo = _e267.xyz;
    float alpha = (body + (glow * (1.0 - body)));
    float3 _e273 = ink;
    return float4((((_e273 * body) + ((halo * glow) * (1.0 - body))) / (max(alpha, 0.0001)).xxx), alpha);
}

float4 fill(FragmentInput_fill fragmentinput_fill) : SV_Target0
{
    Fill told = { fragmentinput_fill.pos, fragmentinput_fill.at, fragmentinput_fill.box, fragmentinput_fill.moment, fragmentinput_fill.params, fragmentinput_fill.color0_, fragmentinput_fill.color1_, fragmentinput_fill.color2_, fragmentinput_fill.color3_, fragmentinput_fill.cut, fragmentinput_fill.opacity };
    Fill f = (Fill)0;

    float2 right_1 = ddx(told.at);
    float2 down_1 = ddy(told.at);
    const float _e5 = coverage(told, right_1, down_1);
    float covered = (_e5 * told.opacity);
    f = told;
    if ((told.box.w <= 0.0)) {
        f.box.w = (1.0 / sqrt(max(abs(((right_1.x * down_1.y) - (right_1.y * down_1.x))), 1e-9)));
    }
    Fill _e28 = f;
    const float4 _e29 = paint(_e28);
    float4 _e31 = f.pos;
    const float2 _e34 = chances(floor(_e31.xy));
    float bright = dot(_e29.xyz, float3(0.3, 0.59, 0.11));
    float _e48 = f.params.z;
    float grain = ((((_e34.x + _e34.y) - 1.0) * _e48) * (0.12 + (bright * (1.0 - bright))));
    float3 rgb = saturate(((_e29.xyz + (grain).xxx) + (((_e34.x - 0.5) / 255.0)).xxx));
    float alpha_1 = (saturate(_e29.w) * covered);
    return float4((rgb * alpha_1), alpha_1);
}
