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

float coverage(Fill f_1, float2 right, float2 down)
{
    float across_edge = (float)0;
    float2 on_axis = (float2)0;
    float2 across = (float2)0;
    bool local = (bool)0;

    float2 half_ = (0.5 * f_1.box.xy);
    float2 q_2 = ((abs((f_1.at - half_)) - half_) + (f_1.box.z).xx);
    float edge = ((length(max(q_2, (0.0).xx)) + min(max(q_2.x, q_2.y), 0.0)) - f_1.box.z);
    across_edge = f_1.box.w;
    on_axis = f_1.box.ww;
    if ((f_1.box.w <= 0.0)) {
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
        across = (_e60 * ((f_1.at >= half_) ? (1.0).xx : (-1.0).xx));
        float2 _e69 = across;
        float2 _e71 = across;
        across_edge = (1.0 / max(length(float2(dot(_e69, right), dot(_e71, down))), 1e-6));
        on_axis = ((1.0).xx / max(float2(length(float2(right.x, down.x)), length(float2(right.y, down.y))), (1e-6).xx));
    }
    float2 _e103 = on_axis;
    float2 cut_1 = saturate(((min((f_1.at - f_1.cut.xy), (f_1.cut.zw - f_1.at)) * _e103) + (0.5).xx));
    float _e109 = across_edge;
    return ((saturate((0.5 - (edge * _e109))) * cut_1.x) * cut_1.y);
}

float4 paint(Fill f_2)
{
    float h = (float)0;
    float3 color = (float3)0;

    float t_1 = f_2.moment.x;
    float side = ((26.0 * max(f_2.params.w, 0.2)) * max(f_2.params.x, 0.05));
    float2 start = (0.5 * f_2.box.xy);
    float2 cell_5 = floor(((f_2.at - start) / (side).xx));
    float2 centre = (start + ((cell_5 + (0.5).xx) * side));
    float2 p_3 = ((centre - start) / (sqrt((f_2.box.x * f_2.box.y))).xx);
    const float2 _e37 = chances(cell_5);
    const float _e47 = cloud(((p_3 * 2.2) + float2((t_1 * 0.055), (-(t_1) * 0.035))));
    const float _e54 = noise_(((p_3 * 4.5) - ((t_1 * 0.09)).xx));
    float clouds = (_e47 + (0.5 * _e54));
    float own = (0.5 + (0.5 * sin(((t_1 * (0.35 + (0.5 * _e37.x))) + (_e37.y * TAU)))));
    h = (smoothstep(-0.32, 0.85, (clouds + ((own - 0.5) * 0.55))) * f_2.params.y);
    float near = (length((centre - f_2.moment.yz)) / 130.0);
    float _e91 = h;
    h = saturate((_e91 + ((f_2.moment.w * exp(((-(near) * near) * 2.0))) * (0.45 + (0.4 * own)))));
    float half_1 = ((0.5 * side) - 1.25);
    float2 q_3 = ((abs((f_2.at - centre)) - (half_1).xx) + ((side * 0.14)).xx);
    float edge_1 = ((length(max(q_3, (0.0).xx)) + min(max(q_3.x, q_3.y), 0.0)) - (side * 0.14));
    float tile = saturate((0.5 - (edge_1 * f_2.box.w)));
    float _e141 = h;
    const float4 _e146 = blend(f_2.color1_, f_2.color2_, ((_e141 * 1.8) - 0.15));
    float _e148 = h;
    const float4 _e153 = blend(_e146, f_2.color3_, ((_e148 * 1.8) - 0.85));
    float2 inner = ((f_2.at - centre) / (side).xx);
    float glass = ((1.0 - (0.32 * (inner.y + 0.5))) - (0.12 * inner.x));
    float rim = ((smoothstep(-1.6, -0.2, edge_1) * saturate((0.35 - inner.y))) * 0.55);
    float _e183 = h;
    color = lerp(f_2.color0_.xyz, (_e153.xyz * glass), (0.09 + (0.91 * _e183)));
    float3 _e190 = color;
    float _e193 = h;
    const float3 _e197 = lit_(_e190, ((_e153.xyz * rim) * (0.12 + _e193)));
    color = _e197;
    float _e208 = h;
    float _e210 = h;
    float3 shine = (((((_e153.xyz * _e153.xyz) * exp((-(max(edge_1, 0.0)) * 0.9))) * _e208) * _e210) * 0.35);
    const float3 _e216 = lit_(f_2.color0_.xyz, shine);
    float3 _e217 = color;
    return float4(lerp(_e216, _e217, (tile * _e153.w)), max(f_2.color0_.w, (tile * _e153.w)));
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
