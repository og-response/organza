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

float4 palette(Fill f_3, float t_1)
{
    float at_2 = (saturate(t_1) * 3.0);
    const float4 _e10 = blend(f_3.color0_, f_3.color1_, smoothstep(0.0, 1.0, at_2));
    const float4 _e15 = blend(_e10, f_3.color2_, smoothstep(1.0, 2.0, at_2));
    const float4 _e20 = blend(_e15, f_3.color3_, smoothstep(2.0, 3.0, at_2));
    return _e20;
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
    float2 q_1 = ((abs((f_4.at - half_)) - half_) + (f_4.box.z).xx);
    float edge = ((length(max(q_1, (0.0).xx)) + min(max(q_1.x, q_1.y), 0.0)) - f_4.box.z);
    across_edge = f_4.box.w;
    on_axis = f_4.box.ww;
    if ((f_4.box.w <= 0.0)) {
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

int naga_mod(int lhs, int rhs) {
    int divisor = ((lhs == int(-2147483647 - 1) & rhs == -1) | (rhs == 0)) ? 1 : rhs;
    return lhs - (lhs / divisor) * divisor;
}

int naga_div(int lhs, int rhs) {
    return lhs / (((lhs == int(-2147483647 - 1) & rhs == -1) | (rhs == 0)) ? 1 : rhs);
}

float net(float2 p_2, float t_2)
{
    float nearest = 8.0;
    float second = 8.0;
    int k = int(0);

    float2 cell_5 = floor(p_2);
    float2 q_2 = (p_2 - cell_5);
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e49 = k;
            k = asint(asuint(_e49) + asuint(int(1)));
        }
        loop_init = false;
        int _e10 = k;
        if ((_e10 < int(9))) {
        } else {
            break;
        }
        {
            int _e13 = k;
            int _e17 = k;
            float2 by = (float2(float(naga_mod(_e13, int(3))), float(naga_div(_e17, int(3)))) - (1.0).xx);
            const float2 _e26 = chances((cell_5 + by));
            float2 lot = (_e26 * TAU);
            float2 apart = (((by + (0.5).xx) + (0.38 * sin((lot + (t_2 * float2(0.9, 1.1)))))) - q_2);
            float away = length(apart);
            float _e43 = second;
            float _e44 = nearest;
            second = min(_e43, max(away, _e44));
            float _e47 = nearest;
            nearest = min(_e47, away);
        }
    }
    float _e52 = second;
    float _e53 = nearest;
    float _e59 = nearest;
    return (exp((-((_e52 - _e53)) * 5.5)) * (0.45 + (0.75 * _e59)));
}

float4 paint(Fill f_5)
{
    float2 p_3 = (float2)0;

    float t_3 = (f_5.moment.x * 0.9);
    const float2 _e5 = middle(f_5);
    p_3 = (_e5 * 4.4);
    float2 apart_1 = (f_5.at - f_5.moment.yz);
    float away_1 = length(apart_1);
    float ring = (((sin(((away_1 * 0.085) - (f_5.moment.x * 5.0))) * exp((-(away_1) / 110.0))) * smoothstep(0.0, 45.0, away_1)) * f_5.moment.w);
    float2 _e34 = p_3;
    p_3 = (_e34 + (((apart_1 / (max(away_1, 1.0)).xx) * ring) * 0.16));
    float2 _e43 = p_3;
    float _e45 = p_3.y;
    float _e53 = p_3.x;
    float2 _e63 = p_3;
    const float _e70 = noise_(((_e63 * 0.9) + ((t_3 * 0.2)).xx));
    p_3 = (_e43 + ((0.24 * float2(sin(((_e45 * 1.9) + (t_3 * 0.7))), cos(((_e53 * 1.7) - (t_3 * 0.6))))) + ((0.2 * _e70)).xx));
    float2 _e76 = p_3;
    const float _e77 = net(_e76, t_3);
    float2 _e78 = p_3;
    const float2 _e80 = turned(_e78, 0.8);
    const float _e88 = net(((_e80 * 1.45) + (7.0).xx), (t_3 * 1.15));
    float light_1 = (((_e77 * 0.8) + (_e88 * 0.45)) + ((_e77 * _e88) * 0.5));
    float sharp = (2.0 * max(f_5.params.w, 0.1));
    float3 net_1 = pow((saturate((light_1 * 1.02))).xxx, float3((sharp * 1.12), sharp, (sharp * 0.9)));
    float far = smoothstep(0.0, 1.0, light_1);
    float2 _e117 = p_3;
    const float _e124 = noise_(((_e117 * 0.25) + ((t_3 * 0.03)).xx));
    float depth = (0.5 + (0.5 * _e124));
    float slant = (1.0 - (f_5.at.y / f_5.box.y));
    const float4 _e146 = palette(f_5, (((0.06 + (0.3 * depth)) + (0.24 * slant)) + (0.16 * far)));
    float3 base_1 = _e146.xyz;
    float3 sun = ((net_1 * f_5.color3_.xyz) * (0.65 + (0.75 * slant)));
    const float3 _e167 = lit_(base_1, (((sun * 1.3) + ((max(ring, 0.0) * 0.12)).xxx) * f_5.params.y));
    return float4(_e167, f_5.color0_.w);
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
    float alpha = (saturate(_e29.w) * covered);
    return float4((rgb * alpha), alpha);
}
