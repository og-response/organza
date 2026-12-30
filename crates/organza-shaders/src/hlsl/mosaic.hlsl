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

float chance(float2 cell)
{
    float3 p_1 = (float3)0;

    p_1 = frac((cell.xyx * float3(0.1031, 0.103, 0.0973)));
    float3 _e9 = p_1;
    float3 _e10 = p_1;
    float3 _e11 = p_1;
    p_1 = (_e9 + (dot(_e10, (_e11.yzx + (33.33).xxx))).xxx);
    float _e20 = p_1.x;
    float _e22 = p_1.y;
    float _e25 = p_1.z;
    return frac(((_e20 + _e22) * _e25));
}

float2 chances(float2 cell_1)
{
    float3 p_2 = (float3)0;

    p_2 = frac((cell_1.xyx * float3(0.1031, 0.103, 0.0973)));
    float3 _e9 = p_2;
    float3 _e10 = p_2;
    float3 _e11 = p_2;
    p_2 = (_e9 + (dot(_e10, (_e11.yzx + (33.33).xxx))).xxx);
    float3 _e19 = p_2;
    float3 _e21 = p_2;
    float3 _e24 = p_2;
    return frac(((_e19.xx + _e21.yz) * _e24.zy));
}

float slope(float2 cell_2, float2 from_corner)
{
    const float _e2 = chance(cell_2);
    float angle_1 = (_e2 * TAU);
    return dot(float2(cos(angle_1), sin(angle_1)), from_corner);
}

float noise_(float2 p_3)
{
    float2 cell_3 = floor(p_3);
    float2 q = (p_3 - cell_3);
    float2 w = (((q * q) * q) * ((q * ((q * 6.0) - (15.0).xx)) + (10.0).xx));
    const float _e15 = slope(cell_3, q);
    const float _e24 = slope((cell_3 + float2(1.0, 0.0)), (q - float2(1.0, 0.0)));
    float top = lerp(_e15, _e24, w.x);
    const float _e35 = slope((cell_3 + float2(0.0, 1.0)), (q - float2(0.0, 1.0)));
    const float _e42 = slope((cell_3 + (1.0).xx), (q - (1.0).xx));
    float low = lerp(_e35, _e42, w.x);
    return (lerp(top, low, w.y) * 1.5);
}

float cloud(float2 p_4)
{
    const float2 _e2 = turned(p_4, 0.6);
    float2 q_1 = ((_e2 * 2.03) + (17.1).xx);
    const float2 _e9 = turned(q_1, 0.6);
    float2 r = ((_e9 * 2.01) + (9.7).xx);
    const float _e15 = noise_(p_4);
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

float coverage(Fill f_1)
{
    float2 half_ = (0.5 * f_1.box.xy);
    float2 q_2 = ((abs((f_1.at - half_)) - half_) + (f_1.box.z).xx);
    float edge = ((length(max(q_2, (0.0).xx)) + min(max(q_2.x, q_2.y), 0.0)) - f_1.box.z);
    float2 cut_1 = saturate(((min((f_1.at - f_1.cut.xy), (f_1.cut.zw - f_1.at)) * f_1.box.w) + (0.5).xx));
    return ((saturate((0.5 - (edge * f_1.box.w))) * cut_1.x) * cut_1.y);
}

float4 paint(Fill f_2)
{
    float h = (float)0;
    float3 color = (float3)0;

    float t_1 = f_2.moment.x;
    float side = ((26.0 * max(f_2.params.w, 0.2)) * max(f_2.params.x, 0.05));
    float2 start = (0.5 * f_2.box.xy);
    float2 cell_4 = floor(((f_2.at - start) / (side).xx));
    float2 centre = (start + ((cell_4 + (0.5).xx) * side));
    float2 p_5 = ((centre - start) / (sqrt((f_2.box.x * f_2.box.y))).xx);
    const float2 _e37 = chances(cell_4);
    const float _e47 = cloud(((p_5 * 2.2) + float2((t_1 * 0.055), (-(t_1) * 0.035))));
    const float _e54 = noise_(((p_5 * 4.5) - ((t_1 * 0.09)).xx));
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
    Fill f = { fragmentinput_fill.pos, fragmentinput_fill.at, fragmentinput_fill.box, fragmentinput_fill.moment, fragmentinput_fill.params, fragmentinput_fill.color0_, fragmentinput_fill.color1_, fragmentinput_fill.color2_, fragmentinput_fill.color3_, fragmentinput_fill.cut, fragmentinput_fill.opacity };
    const float _e1 = coverage(f);
    float covered = (_e1 * f.opacity);
    const float4 _e4 = paint(f);
    const float2 _e8 = chances(floor(f.pos.xy));
    float bright = dot(_e4.xyz, float3(0.3, 0.59, 0.11));
    float grain = ((((_e8.x + _e8.y) - 1.0) * f.params.z) * (0.12 + (bright * (1.0 - bright))));
    float3 rgb = saturate(((_e4.xyz + (grain).xxx) + (((_e8.x - 0.5) / 255.0)).xxx));
    float alpha = (saturate(_e4.w) * covered);
    return float4((rgb * alpha), alpha);
}
