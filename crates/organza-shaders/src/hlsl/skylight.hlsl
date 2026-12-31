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
    float2 at_1 : LOC0;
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

float unit(Fill f_1)
{
    return (sqrt(max((f_1.box.x * f_1.box.y), 1.0)) * max(f_1.params.x, 0.01));
}

int2 naga_f2i32(float2 value) {
    return int2(clamp(value, -2147483600.0, 2147483500.0));
}

uint stirred(float2 cell)
{
    uint bits = (uint)0;

    uint2 at_2 = uint2(naga_f2i32(cell));
    bits = (((at_2.x * 2748931179u) + (at_2.y * 1603150295u)) + 745650255u);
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
    float angle = (_e2 * TAU);
    return dot(float2(cos(angle), sin(angle)), from_corner);
}

float noise_(float2 p)
{
    float2 cell_4 = floor(p);
    float2 q = (p - cell_4);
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

float dust(float2 at, float t_1, float cell_size, float seed)
{
    float2 q_2 = (at + float2(((sin(((t_1 * 0.31) + seed)) * 22.0) + (t_1 * 3.0)), (t_1 * (5.0 + seed))));
    float2 cell_5 = floor((q_2 / (cell_size).xx));
    const float2 _e25 = chances((cell_5 + ((seed * 17.0)).xx));
    float2 apart = (q_2 - (((cell_5 + (0.2).xx) + (0.6 * _e25)) * cell_size));
    float life = (0.5 + (0.5 * sin(((t_1 * (0.6 + _e25.x)) + (_e25.y * TAU)))));
    const float _e56 = chance((cell_5 + (seed).xx));
    return ((smoothstep((1.5 + _e25.y), 0.0, length(apart)) * life) * step(0.45, _e56));
}

float4 paint(Fill f_3)
{
    float3 color = (float3)0;

    float t_2 = f_3.moment.x;
    const float _e3 = unit(f_3);
    float lean = (((f_3.moment.y / f_3.box.x) - 0.5) * f_3.moment.w);
    float2 source = float2((f_3.box.x * ((0.5 + (0.12 * sin((t_2 * 0.11)))) + (0.16 * lean))), (-0.42 * f_3.box.y));
    float2 ray = (f_3.at - source);
    float far = (length(ray) / _e3);
    float angle_1 = (atan2(ray.x, ray.y) - (lean * 0.25));
    const float _e50 = noise_(float2(((angle_1 * 5.0) + (t_2 * 0.05)), (t_2 * 0.1)));
    const float _e61 = noise_(float2(((angle_1 * 15.0) - (t_2 * 0.09)), ((t_2 * 0.16) + 5.0)));
    const float _e72 = noise_(float2(((angle_1 * 43.0) + (t_2 * 0.12)), ((t_2 * 0.21) + 11.0)));
    float shaft = saturate((((0.34 + (0.52 * _e50)) + (0.3 * _e61)) + (0.12 * _e72)));
    float cone = exp(((-(angle_1) * angle_1) * 2.6));
    float fade = (exp((-(far) * 1.05)) * 2.1);
    float light_1 = ((((shaft * shaft) * cone) * fade) * f_3.params.y);
    const float4 _e107 = blend(f_3.color3_, f_3.color2_, ((far * 0.9) - 0.15));
    const float4 _e117 = blend(_e107, f_3.color1_, (((far * 0.9) - 0.75) + (abs(angle_1) * 0.5)));
    float haze = ((exp((-(far) * 1.9)) * 0.55) * f_3.params.y);
    const float3 _e138 = lit_(f_3.color0_.xyz, ((_e117.xyz * _e117.xyz) * ((light_1 * 2.1) + (haze * 0.6))));
    color = _e138;
    const float _e143 = dust(f_3.at, t_2, 46.0, 1.0);
    const float _e149 = dust(f_3.at, (t_2 * 0.7), 31.0, 4.0);
    float specks = (_e143 + (0.7 * _e149));
    float3 _e153 = color;
    const float3 _e165 = lit_(_e153, (((f_3.color3_.xyz * specks) * f_3.params.w) * (0.08 + (light_1 * 1.3))));
    color = _e165;
    float3 _e166 = color;
    return float4(_e166, f_3.color0_.w);
}

float4 fill(FragmentInput_fill fragmentinput_fill) : SV_Target0
{
    Fill told = { fragmentinput_fill.pos, fragmentinput_fill.at_1, fragmentinput_fill.box, fragmentinput_fill.moment, fragmentinput_fill.params, fragmentinput_fill.color0_, fragmentinput_fill.color1_, fragmentinput_fill.color2_, fragmentinput_fill.color3_, fragmentinput_fill.cut, fragmentinput_fill.opacity };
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
    float alpha = (saturate(_e29.w) * covered);
    return float4((rgb * alpha), alpha);
}
