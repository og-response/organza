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

float chance(float2 cell)
{
    float3 p = (float3)0;

    p = frac((cell.xyx * float3(0.1031, 0.103, 0.0973)));
    float3 _e9 = p;
    float3 _e10 = p;
    float3 _e11 = p;
    p = (_e9 + (dot(_e10, (_e11.yzx + (33.33).xxx))).xxx);
    float _e20 = p.x;
    float _e22 = p.y;
    float _e25 = p.z;
    return frac(((_e20 + _e22) * _e25));
}

float2 chances(float2 cell_1)
{
    float3 p_1 = (float3)0;

    p_1 = frac((cell_1.xyx * float3(0.1031, 0.103, 0.0973)));
    float3 _e9 = p_1;
    float3 _e10 = p_1;
    float3 _e11 = p_1;
    p_1 = (_e9 + (dot(_e10, (_e11.yzx + (33.33).xxx))).xxx);
    float3 _e19 = p_1;
    float3 _e21 = p_1;
    float3 _e24 = p_1;
    return frac(((_e19.xx + _e21.yz) * _e24.zy));
}

float slope(float2 cell_2, float2 from_corner)
{
    const float _e2 = chance(cell_2);
    float angle = (_e2 * TAU);
    return dot(float2(cos(angle), sin(angle)), from_corner);
}

float noise_(float2 p_2)
{
    float2 cell_3 = floor(p_2);
    float2 q = (p_2 - cell_3);
    float2 w = (((q * q) * q) * ((q * ((q * 6.0) - (15.0).xx)) + (10.0).xx));
    const float _e15 = slope(cell_3, q);
    const float _e24 = slope((cell_3 + float2(1.0, 0.0)), (q - float2(1.0, 0.0)));
    float top = lerp(_e15, _e24, w.x);
    const float _e35 = slope((cell_3 + float2(0.0, 1.0)), (q - float2(0.0, 1.0)));
    const float _e42 = slope((cell_3 + (1.0).xx), (q - (1.0).xx));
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

float coverage(Fill f_2)
{
    float2 half_ = (0.5 * f_2.box.xy);
    float2 q_1 = ((abs((f_2.at - half_)) - half_) + (f_2.box.z).xx);
    float edge = ((length(max(q_1, (0.0).xx)) + min(max(q_1.x, q_1.y), 0.0)) - f_2.box.z);
    float2 cut_1 = saturate(((min((f_2.at - f_2.cut.xy), (f_2.cut.zw - f_2.at)) * f_2.box.w) + (0.5).xx));
    return ((saturate((0.5 - (edge * f_2.box.w))) * cut_1.x) * cut_1.y);
}

float dust(float2 at, float t_1, float cell_size, float seed)
{
    float2 q_2 = (at + float2(((sin(((t_1 * 0.31) + seed)) * 22.0) + (t_1 * 3.0)), (t_1 * (5.0 + seed))));
    float2 cell_4 = floor((q_2 / (cell_size).xx));
    const float2 _e25 = chances((cell_4 + ((seed * 17.0)).xx));
    float2 apart = (q_2 - (((cell_4 + (0.2).xx) + (0.6 * _e25)) * cell_size));
    float life = (0.5 + (0.5 * sin(((t_1 * (0.6 + _e25.x)) + (_e25.y * TAU)))));
    const float _e56 = chance((cell_4 + (seed).xx));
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
    Fill f = { fragmentinput_fill.pos, fragmentinput_fill.at_1, fragmentinput_fill.box, fragmentinput_fill.moment, fragmentinput_fill.params, fragmentinput_fill.color0_, fragmentinput_fill.color1_, fragmentinput_fill.color2_, fragmentinput_fill.color3_, fragmentinput_fill.cut, fragmentinput_fill.opacity };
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
