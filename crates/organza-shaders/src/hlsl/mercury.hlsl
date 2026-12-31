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

float2 chances(float2 cell_1)
{
    const uint _e1 = stirred(cell_1);
    return (float2(float((_e1 & 65535u)), float((_e1 >> 16u))) / (65536.0).xx);
}

float4 blend(float4 a, float4 b, float t)
{
    float w = saturate(t);
    return float4(sqrt(lerp((a.xyz * a.xyz), (b.xyz * b.xyz), w)), lerp(a.w, b.w, w));
}

float4 palette(Fill f_4, float t_1)
{
    float at_2 = (saturate(t_1) * 3.0);
    const float4 _e10 = blend(f_4.color0_, f_4.color1_, smoothstep(0.0, 1.0, at_2));
    const float4 _e15 = blend(_e10, f_4.color2_, smoothstep(1.0, 2.0, at_2));
    const float4 _e20 = blend(_e15, f_4.color3_, smoothstep(2.0, 3.0, at_2));
    return _e20;
}

float coverage(Fill f_5, float2 right, float2 down)
{
    float across_edge = (float)0;
    float2 on_axis = (float2)0;
    float2 across = (float2)0;
    bool local = (bool)0;

    float2 half_ = (0.5 * f_5.box.xy);
    float2 q_1 = ((abs((f_5.at - half_)) - half_) + (f_5.box.z).xx);
    float edge = ((length(max(q_1, (0.0).xx)) + min(max(q_1.x, q_1.y), 0.0)) - f_5.box.z);
    across_edge = f_5.box.w;
    on_axis = f_5.box.ww;
    if ((f_5.box.w <= 0.0)) {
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
        across = (_e60 * ((f_5.at >= half_) ? (1.0).xx : (-1.0).xx));
        float2 _e69 = across;
        float2 _e71 = across;
        across_edge = (1.0 / max(length(float2(dot(_e69, right), dot(_e71, down))), 1e-6));
        on_axis = ((1.0).xx / max(float2(length(float2(right.x, down.x)), length(float2(right.y, down.y))), (1e-6).xx));
    }
    float2 _e103 = on_axis;
    float2 cut_1 = saturate(((min((f_5.at - f_5.cut.xy), (f_5.cut.zw - f_5.at)) * _e103) + (0.5).xx));
    float _e109 = across_edge;
    return ((saturate((0.5 - (edge * _e109))) * cut_1.x) * cut_1.y);
}

float surface(float2 p, float t_2)
{
    float2 q = (float2)0;

    q = p;
    float2 _e3 = q;
    float _e5 = q.y;
    float _e13 = q.x;
    q = (_e3 + (0.3 * float2(sin(((_e5 * 2.3) + (t_2 * 0.8))), cos(((_e13 * 1.9) - (t_2 * 0.7))))));
    float2 _e24 = q;
    float _e26 = q.y;
    float _e36 = q.x;
    q = (_e24 + (0.17 * float2(sin((((_e26 * 4.1) - (t_2 * 0.9)) + 1.3)), cos((((_e36 * 3.7) + (t_2 * 0.6)) + 0.7)))));
    float2 _e49 = q;
    float _e51 = q.y;
    float _e59 = q.x;
    q = (_e49 + (0.09 * float2(sin(((_e51 * 7.7) + (t_2 * 0.7))), cos(((_e59 * 8.3) - (t_2 * 0.5))))));
    float _e71 = q.x;
    float _e75 = q.y;
    float _e83 = q.y;
    float _e87 = q.x;
    return ((sin(((_e71 * 2.7) + (_e75 * 1.1))) * 0.5) + (cos((((_e83 * 3.1) - (_e87 * 0.7)) + (t_2 * 0.3))) * 0.5));
}

float room(float3 n)
{
    float up = ((-(n.y) * 0.8) - (n.x * 0.35));
    float window = (smoothstep(0.1, 0.26, up) * (1.0 - smoothstep(0.52, 0.66, up)));
    float sky = (smoothstep(0.55, 1.05, up) * 0.55);
    float floor_ = (smoothstep(-0.2, -0.75, up) * 0.42);
    float strip = (smoothstep(0.05, 0.0, abs((up + 0.42))) * 0.55);
    return saturate(((((0.1 + (0.8 * window)) + sky) + floor_) + strip));
}

float4 paint(Fill f_6)
{
    float t_3 = (f_6.moment.x * 0.55);
    const float2 _e5 = middle(f_6);
    float2 p_1 = (_e5 * 1.45);
    const float2 _e8 = pointer(f_6);
    float2 apart = (p_1 - (_e8 * 1.45));
    float dent = (exp((-(dot(apart, apart)) * 7.0)) * f_6.moment.w);
    const float _e21 = surface(p_1, t_3);
    const float _e25 = surface((p_1 + float2(0.008, 0.0)), t_3);
    float slope_x = ((_e25 - _e21) / 0.008);
    const float _e31 = surface((p_1 + float2(0.0, 0.008)), t_3);
    float slope_y = ((_e31 - _e21) / 0.008);
    float2 tilt = (((float2(-(slope_x), -(slope_y)) * 0.4) - ((apart * dent) * 3.5)) * f_6.params.y);
    float3 n_1 = normalize(float3(tilt, 1.0));
    float3 mirror = float3(((2.0 * n_1.z) * n_1.xy), (((2.0 * n_1.z) * n_1.z) - 1.0));
    float split = (0.016 * f_6.params.w);
    const float _e70 = room((mirror + float3(0.0, split, 0.0)));
    const float _e71 = room(mirror);
    const float _e76 = room((mirror - float3(0.0, split, 0.0)));
    float3 light = float3(_e70, _e71, _e76);
    float rim = (pow((1.0 - n_1.z), 3.0) * 0.5);
    const float4 _e87 = palette(f_6, (light.x + rim));
    const float4 _e91 = palette(f_6, (light.y + rim));
    const float4 _e95 = palette(f_6, (light.z + rim));
    float3 base = float3(_e87.x, _e91.y, _e95.z);
    const float4 _e99 = palette(f_6, light.y);
    return float4(base, _e99.w);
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
