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

float2 middle(Fill f_2)
{
    const float _e7 = unit(f_2);
    return ((f_2.at - (0.5 * f_2.box.xy)) / (_e7).xx);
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

float coverage(Fill f_3, float2 right, float2 down)
{
    float across_edge = (float)0;
    float2 on_axis = (float2)0;
    float2 across = (float2)0;
    bool local = (bool)0;

    float2 half_ = (0.5 * f_3.box.xy);
    float2 q_1 = ((abs((f_3.at - half_)) - half_) + (f_3.box.z).xx);
    float edge = ((length(max(q_1, (0.0).xx)) + min(max(q_1.x, q_1.y), 0.0)) - f_3.box.z);
    across_edge = f_3.box.w;
    on_axis = f_3.box.ww;
    if ((f_3.box.w <= 0.0)) {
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
        across = (_e60 * ((f_3.at >= half_) ? (1.0).xx : (-1.0).xx));
        float2 _e69 = across;
        float2 _e71 = across;
        across_edge = (1.0 / max(length(float2(dot(_e69, right), dot(_e71, down))), 1e-6));
        on_axis = ((1.0).xx / max(float2(length(float2(right.x, down.x)), length(float2(right.y, down.y))), (1e-6).xx));
    }
    float2 _e103 = on_axis;
    float2 cut_1 = saturate(((min((f_3.at - f_3.cut.xy), (f_3.cut.zw - f_3.at)) * _e103) + (0.5).xx));
    float _e109 = across_edge;
    return ((saturate((0.5 - (edge * _e109))) * cut_1.x) * cut_1.y);
}

float stars(float2 at, float t_1, float share)
{
    float2 cell_5 = floor((at / (26.0).xx));
    const float2 _e10 = chances((cell_5 + (3.0).xx));
    float2 apart = (at - (((cell_5 + (0.15).xx) + (0.7 * _e10)) * 26.0));
    const float _e23 = chance((cell_5 + (91.0).xx));
    float shines = step((1.0 - (0.34 * share)), _e23);
    float twinkle = (0.65 + (0.35 * sin(((t_1 * (1.0 + (2.0 * _e10.x))) + (_e10.y * TAU)))));
    return (((shines * twinkle) * smoothstep(1.25, 0.1, length(apart))) * (0.25 + ((0.75 * _e10.x) * _e10.x)));
}

float2 curtain(float2 p_1, float t_2, float depth)
{
    const float _e13 = noise_(float2(((p_1.x * 0.85) + (depth * 7.3)), ((t_2 * 0.16) + depth)));
    const float _e28 = noise_(float2(((p_1.x * 2.3) - (t_2 * 0.1)), ((depth * 3.1) + (t_2 * 0.11))));
    float bend = ((_e13 * 0.42) + (_e28 * 0.13));
    float foot = ((0.24 - (depth * 0.2)) + bend);
    float up = (foot - p_1.y);
    const float _e54 = noise_(float2((((p_1.x * 11.0) + (bend * 9.0)) + (t_2 * 0.35)), ((t_2 * 0.22) + (depth * 5.0))));
    const float _e74 = noise_(float2((((p_1.x * 29.0) - (bend * 14.0)) - (t_2 * 0.5)), ((depth * 11.0) + (t_2 * 0.3))));
    float rays = ((0.62 + (0.38 * _e54)) + (0.22 * _e74));
    const float _e90 = noise_(float2(((p_1.x * 0.9) - (t_2 * 0.13)), ((depth * 9.0) + (t_2 * 0.07))));
    float patch = smoothstep(-0.55, 0.65, (_e90 + 0.12));
    float below = smoothstep(-0.07, 0.035, up);
    float light_1 = (((below * (exp((-(max(up, 0.0)) * (2.9 - depth))) + (0.55 * exp((-(max(up, 0.0)) * 13.0))))) * rays) * patch);
    return float2(max(light_1, 0.0), saturate((up * 1.7)));
}

float4 paint(Fill f_4)
{
    float3 color = (float3)0;
    int k = int(0);

    float t_3 = (f_4.moment.x * 0.9);
    const float2 _e5 = middle(f_4);
    float down_1 = (f_4.at.y / f_4.box.y);
    color = (f_4.color0_.xyz * (0.55 + (0.75 * down_1)));
    float3 _e19 = color;
    color = (_e19 + ((f_4.color1_.xyz * 0.1) * smoothstep(0.45, 1.05, down_1)));
    float3 _e29 = color;
    const float _e37 = stars(f_4.at, t_3, f_4.params.w);
    color = (_e29 + ((float3(0.85, 0.92, 1.0) * _e37) * (1.0 - (0.6 * down_1))));
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e83 = k;
            k = asint(asuint(_e83) + asuint(int(1)));
        }
        loop_init = false;
        int _e47 = k;
        if ((_e47 < int(3))) {
        } else {
            break;
        }
        {
            int _e50 = k;
            float depth_1 = (float(_e50) * 0.5);
            const float2 _e54 = curtain(_e5, t_3, depth_1);
            const float4 _e60 = blend(f_4.color1_, f_4.color2_, (_e54.y * 1.9));
            const float4 _e67 = blend(_e60, f_4.color3_, ((_e54.y * 1.9) - 0.75));
            float3 hue = _e67.xyz;
            float3 _e69 = color;
            const float3 _e82 = lit_(_e69, ((((hue * sqrt(hue)) * _e54.x) * (2.1 - (depth_1 * 0.8))) * f_4.params.y));
            color = _e82;
        }
    }
    float3 _e86 = color;
    return float4(_e86, f_4.color0_.w);
}

float4 fill(FragmentInput_fill fragmentinput_fill) : SV_Target0
{
    Fill told = { fragmentinput_fill.pos, fragmentinput_fill.at_1, fragmentinput_fill.box, fragmentinput_fill.moment, fragmentinput_fill.params, fragmentinput_fill.color0_, fragmentinput_fill.color1_, fragmentinput_fill.color2_, fragmentinput_fill.color3_, fragmentinput_fill.cut, fragmentinput_fill.opacity };
    Fill f = (Fill)0;

    float2 right_1 = ddx(told.at);
    float2 down_2 = ddy(told.at);
    const float _e5 = coverage(told, right_1, down_2);
    float covered = (_e5 * told.opacity);
    f = told;
    if ((told.box.w <= 0.0)) {
        f.box.w = (1.0 / sqrt(max(abs(((right_1.x * down_2.y) - (right_1.y * down_2.x))), 1e-9)));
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
