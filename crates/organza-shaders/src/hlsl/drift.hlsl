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

float unit(Fill f_1)
{
    return (sqrt(max((f_1.box.x * f_1.box.y), 1.0)) * max(f_1.params.x, 0.01));
}

float2 middle(Fill f_2)
{
    const float _e7 = unit(f_2);
    return ((f_2.at - (0.5 * f_2.box.xy)) / (_e7).xx);
}

float2 pointer(Fill f_3)
{
    const float _e8 = unit(f_3);
    return ((f_3.moment.yz - (0.5 * f_3.box.xy)) / (_e8).xx);
}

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

float cloud(float2 p_2)
{
    const float2 _e2 = turned(p_2, 0.6);
    float2 q_1 = ((_e2 * 2.03) + (17.1).xx);
    const float2 _e9 = turned(q_1, 0.6);
    float2 r = ((_e9 * 2.01) + (9.7).xx);
    const float _e15 = noise_(p_2);
    const float _e18 = noise_(q_1);
    const float _e22 = noise_(r);
    return (((_e15 * 0.57) + (_e18 * 0.285)) + (_e22 * 0.145));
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

float coverage(Fill f_4, float2 right, float2 down)
{
    float across_edge = (float)0;
    float2 on_axis = (float2)0;
    float2 across = (float2)0;
    bool local = (bool)0;

    float2 half_ = (0.5 * f_4.box.xy);
    float2 q_2 = ((abs((f_4.at - half_)) - half_) + (f_4.box.z).xx);
    float edge = ((length(max(q_2, (0.0).xx)) + min(max(q_2.x, q_2.y), 0.0)) - f_4.box.z);
    across_edge = f_4.box.w;
    on_axis = f_4.box.ww;
    if ((f_4.box.w <= 0.0)) {
        across = ((q_2.x > q_2.y) ? float2(1.0, 0.0) : float2(0.0, 1.0));
        if ((q_2.x > 0.0)) {
            local = (q_2.y > 0.0);
        } else {
            local = false;
        }
        bool _e58 = local;
        if (_e58) {
            across = normalize(q_2);
        }
        float2 _e60 = across;
        across = (_e60 * ((f_4.at >= half_) ? (1.0).xx : (-1.0).xx));
        float2 _e69 = across;
        float2 _e71 = across;
        across_edge = (1.0 / max(length(float2(dot(_e69, right), dot(_e71, down))), 1e-6));
        on_axis = ((1.0).xx / max(float2(length(float2(right.x, down.x)), length(float2(right.y, down.y))), (1e-6).xx));
    }
    float2 _e103 = on_axis;
    float2 cut_1 = saturate(((min((f_4.at - f_4.cut.xy), (f_4.cut.zw - f_4.at)) * _e103) + (0.5).xx));
    float _e109 = across_edge;
    return ((saturate((0.5 - (edge * _e109))) * cut_1.x) * cut_1.y);
}

float2 layer(float2 p_3, float t_1, float share, float px)
{
    float2 light_1 = (0.0).xx;
    int k = int(0);

    float2 cell_5 = floor(p_3);
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e110 = k;
            k = asint(asuint(_e110) + asuint(int(1)));
        }
        loop_init = false;
        int _e10 = k;
        if ((_e10 < int(4))) {
        } else {
            break;
        }
        {
            int _e17 = k;
            int _e22 = k;
            float2 at_2 = ((cell_5 + (bool2(((_e17 & int(1)) == int(1)), ((_e22 & int(2)) == int(2))) ? (1.0).xx : (0.0).xx)) - step(frac(p_3), (0.5).xx));
            const float2 _e35 = chances(at_2);
            float2 apart = (((p_3 - at_2) - (0.5).xx) - ((_e35 - (0.5).xx) * 0.8));
            const float _e49 = chance((at_2 + (47.0).xx));
            const float _e57 = chance((at_2 + (13.0).xx));
            float shines = step((1.0 - (0.62 * share)), _e57);
            float bright = (shines * (0.18 + ((((0.82 * _e49) * _e49) * _e49) * _e49)));
            float away = length(apart);
            float twinkle = (0.8 + (0.2 * sin(((t_1 * (0.7 + (_e35.x * 2.0))) + (_e35.y * TAU)))));
            float core = smoothstep((px * (1.3 + _e49)), (px * 0.2), away);
            float halo = (((((0.001 / ((away * away) + 0.001)) * smoothstep(0.5, 0.0, away)) * _e49) * _e49) * _e49);
            float2 _e101 = light_1;
            light_1 = (_e101 + float2((((core + (halo * 0.55)) * bright) * twinkle), (halo * bright)));
        }
    }
    float2 _e113 = light_1;
    return _e113;
}

float4 paint(Fill f_5)
{
    float3 color = (float3)0;
    float cells = 6.0;
    float speed = 1.0;
    int k_1 = int(0);

    float t_2 = f_5.moment.x;
    const float2 _e3 = middle(f_5);
    const float2 _e4 = pointer(f_5);
    float2 lean = ((_e4 * f_5.moment.w) * 0.06);
    float2 way = float2((t_2 * 0.01), (t_2 * 0.004));
    float2 q_3 = (((_e3 * 1.3) + (way * 1.5)) + (lean * 0.3));
    const float _e26 = cloud((q_3 + (4.0).xx));
    const float _e32 = cloud(((q_3 * 1.1) - (8.0).xx));
    float2 warp = float2(_e26, _e32);
    const float _e43 = cloud((((q_3 * 1.2) + (warp * 1.1)) + ((t_2 * 0.012)).xx));
    float thick = smoothstep(-0.38, 0.62, (_e43 + 0.06));
    float other = smoothstep(-0.05, 0.6, warp.x);
    float lanes = smoothstep(0.02, 0.3, abs((warp.y + 0.05)));
    const float4 _e62 = blend(f_5.color1_, f_5.color2_, other);
    float3 hue = _e62.xyz;
    color = f_5.color0_.xyz;
    float3 _e67 = color;
    const float3 _e80 = lit_(_e67, (((((hue * hue) * thick) * (0.45 + (0.55 * lanes))) * 1.9) * f_5.params.y));
    color = _e80;
    bool loop_init_1 = true;
    while(true) {
        if (!loop_init_1) {
            int _e138 = k_1;
            k_1 = asint(asuint(_e138) + asuint(int(1)));
        }
        loop_init_1 = false;
        int _e87 = k_1;
        if ((_e87 < int(3))) {
        } else {
            break;
        }
        {
            float _e90 = cells;
            const float _e91 = unit(f_5);
            float fit = min(_e90, (_e91 / 30.0));
            float _e95 = speed;
            float _e100 = speed;
            int _e104 = k_1;
            const float _e112 = unit(f_5);
            const float2 _e114 = layer(((((_e3 + ((way * _e95) * 2.0)) + (lean * _e100)) * fit) + ((float(_e104) * 31.7)).xx), t_2, f_5.params.w, (fit / _e112));
            float3 _e115 = color;
            float _e120 = speed;
            const float3 _e131 = lit_(_e115, (((f_5.color3_.xyz * _e114.x) * ((1.4 / _e120) + 0.5)) + ((hue * _e114.y) * 0.8)));
            color = _e131;
            float _e132 = cells;
            cells = (_e132 * 1.75);
            float _e135 = speed;
            speed = (_e135 * 0.6);
        }
    }
    float3 _e141 = color;
    return float4(_e141, f_5.color0_.w);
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
    float bright_1 = dot(_e29.xyz, float3(0.3, 0.59, 0.11));
    float _e48 = f.params.z;
    float grain = ((((_e34.x + _e34.y) - 1.0) * _e48) * (0.12 + (bright_1 * (1.0 - bright_1))));
    float3 rgb = saturate(((_e29.xyz + (grain).xxx) + (((_e34.x - 0.5) / 255.0)).xxx));
    float alpha = (saturate(_e29.w) * covered);
    return float4((rgb * alpha), alpha);
}
