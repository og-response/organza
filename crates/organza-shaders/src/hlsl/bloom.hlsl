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

float4 paint(Fill f_5)
{
    float2 p_1 = (float2)0;

    float t = (f_5.moment.x * 0.32);
    const float2 _e5 = middle(f_5);
    p_1 = _e5;
    float2 _e7 = p_1;
    const float2 _e8 = pointer(f_5);
    float2 apart = (_e7 - _e8);
    float2 _e10 = p_1;
    p_1 = (_e10 + (((apart * exp((-(dot(apart, apart)) * 9.0))) * 0.55) * f_5.moment.w));
    float2 _e23 = p_1;
    const float _e31 = noise_(((_e23 * 1.35) + float2((t * 0.5), 3.0)));
    float2 _e32 = p_1;
    const float _e41 = noise_(((_e32 * 1.35) + float2(7.0, (-(t) * 0.45))));
    float2 slow = float2(_e31, _e41);
    float2 _e43 = p_1;
    float2 q_2 = (_e43 + ((slow * 0.75) * f_5.params.y));
    const float _e58 = noise_(((q_2 * 2.1) + float2((-(t) * 0.6), 11.0)));
    const float _e66 = noise_(((q_2 * 2.1) + float2(5.0, (t * 0.7))));
    float2 fine = float2(_e58, _e66);
    float2 r = (q_2 + ((fine * 0.26) * f_5.params.y));
    float sharp = (4.6 * max(f_5.params.w, 0.05));
    float2 a = (r - float2((0.46 * cos((t * 0.9))), (0.34 * sin((t * 1.1)))));
    float2 b = (r - float2((0.5 * cos(((t * 0.7) + 2.2))), (0.36 * sin(((t * 0.8) + 1.4)))));
    float2 c = (r - float2((0.48 * cos(((t * 0.8) + 4.1))), (0.38 * sin(((t * 1.0) + 3.6)))));
    float2 d = (r - float2((0.4 * sin(((t * 0.6) + 0.6))), (0.42 * cos(((t * 0.9) + 5.2)))));
    float4 w_1 = exp(((-(sharp) * float4(dot(a, a), dot(b, b), dot(c, c), dot(d, d))) * 1.6));
    float sum = (((w_1.x + w_1.y) + w_1.z) + w_1.w);
    float3 rgb = ((((((f_5.color0_.xyz * f_5.color0_.xyz) * w_1.x) + ((f_5.color1_.xyz * f_5.color1_.xyz) * w_1.y)) + ((f_5.color2_.xyz * f_5.color2_.xyz) * w_1.z)) + ((f_5.color3_.xyz * f_5.color3_.xyz) * w_1.w)) / (sum).xxx);
    float alpha = (((((f_5.color0_.w * w_1.x) + (f_5.color1_.w * w_1.y)) + (f_5.color2_.w * w_1.z)) + (f_5.color3_.w * w_1.w)) / sum);
    const float _e219 = noise_((((r * 1.6) + (21.0).xx) + ((t * 0.3)).xx));
    float thick = (0.5 + (0.5 * _e219));
    return float4((sqrt(rgb) * (0.84 + (0.26 * thick))), alpha);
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
    float3 rgb_1 = saturate(((_e29.xyz + (grain).xxx) + (((_e34.x - 0.5) / 255.0)).xxx));
    float alpha_1 = (saturate(_e29.w) * covered);
    return float4((rgb_1 * alpha_1), alpha_1);
}
