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

float cloth(float2 p_1, float t_2)
{
    float2 q = (float2)0;

    q = p_1;
    float _e4 = q.x;
    float _e6 = q.y;
    float _e16 = q.y;
    q.x = (_e4 + ((0.42 * sin(((_e6 * 1.5) + (t_2 * 0.7)))) + (0.16 * sin((((_e16 * 3.7) - (t_2 * 0.9)) + 1.7)))));
    float _e30 = q.y;
    float _e32 = q.x;
    float _e42 = q.x;
    q.y = (_e30 + ((0.3 * sin(((_e32 * 1.9) - (t_2 * 0.5)))) + (0.1 * sin(((_e42 * 4.3) + (t_2 * 0.8))))));
    float _e54 = q.x;
    float _e58 = q.y;
    float long_ = sin(((_e54 * 4.2) + (0.9 * sin(((_e58 * 1.3) + (t_2 * 0.4))))));
    float _e70 = q.x;
    float _e74 = q.y;
    float _e82 = q.y;
    float short_ = sin(((((_e70 * 9.7) + (_e74 * 1.9)) - (t_2 * 0.6)) + (1.6 * sin((_e82 * 2.1)))));
    return ((0.5 * long_) + ((0.2 * short_) * (0.65 + (0.35 * long_))));
}

float4 paint(Fill f_5)
{
    float3 color = (float3)0;

    float t_3 = (f_5.moment.x * 0.55);
    const float2 _e5 = middle(f_5);
    const float2 _e9 = turned((_e5 * 1.5), -0.6);
    const float _e11 = cloth(_e9, t_3);
    const float _e15 = cloth((_e9 + float2(0.01, 0.0)), t_3);
    float slope_x = ((_e15 - _e11) / 0.01);
    const float _e21 = cloth((_e9 + float2(0.0, 0.01)), t_3);
    float slope_y = ((_e21 - _e11) / 0.01);
    float3 n = normalize(float3(((float2(-(slope_x), -(slope_y)) * 0.42) * f_5.params.y), 1.0));
    float3 light_1 = float3(-0.621119, -0.42075804, 0.6611912);
    float toward = dot(n, light_1);
    float soft = pow((0.5 + (0.5 * toward)), 2.2);
    float sheen = pow(saturate(dot(n, normalize((light_1 + float3(0.0, 0.0, 1.0))))), 38.0);
    float edge_1 = (pow((1.0 - n.z), 1.6) * saturate((toward + 0.35)));
    float deep = smoothstep(-0.75, 0.65, _e11);
    const float4 _e73 = palette(f_5, (soft * (0.45 + (0.42 * deep))));
    color = _e73.xyz;
    float3 _e76 = color;
    const float3 _e88 = lit_(_e76, ((f_5.color3_.xyz * (0.75 * sheen)) + (f_5.color2_.xyz * (0.4 * edge_1))));
    color = _e88;
    float thread = (sin(((f_5.at.x + (f_5.at.y * 0.35)) * 2.1)) * sin(((f_5.at.y - (f_5.at.x * 0.35)) * 2.1)));
    float3 _e110 = color;
    color = (_e110 * (1.0 + ((thread * 0.03) * f_5.params.w)));
    float3 _e119 = color;
    const float4 _e120 = palette(f_5, deep);
    return float4(_e119, _e120.w);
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
