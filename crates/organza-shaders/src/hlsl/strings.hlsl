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
    float2 q = ((abs((f_4.at - half_)) - half_) + (f_4.box.z).xx);
    float edge = ((length(max(q, (0.0).xx)) + min(max(q.x, q.y), 0.0)) - f_4.box.z);
    across_edge = f_4.box.w;
    on_axis = f_4.box.ww;
    if ((f_4.box.w <= 0.0)) {
        across = ((q.x > q.y) ? float2(1.0, 0.0) : float2(0.0, 1.0));
        if ((q.x > 0.0)) {
            local = (q.y > 0.0);
        } else {
            local = false;
        }
        bool _e58 = local;
        if (_e58) {
            across = normalize(q);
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
    float3 light_1 = (0.0).xxx;
    int k = int(0);
    float y = (float)0;

    float t_1 = (f_5.moment.x * 0.5);
    const float _e5 = unit(f_5);
    const float2 _e6 = middle(f_5);
    const float2 _e7 = pointer(f_5);
    float pull = (f_5.moment.w * exp(-(pow(((_e6.x - _e7.x) * 3.2), 2.0))));
    float ends = (smoothstep(0.0, 0.18, (f_5.at.x / f_5.box.x)) * smoothstep(1.0, 0.82, (f_5.at.x / f_5.box.x)));
    float thick = max(f_5.params.w, 0.1);
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e239 = k;
            k = asint(asuint(_e239) + asuint(int(1)));
        }
        loop_init = false;
        int _e46 = k;
        if ((_e46 < int(26))) {
        } else {
            break;
        }
        {
            int _e49 = k;
            float s = (float(_e49) / 25.0);
            float phase = (s * 2.6);
            float swing = (((sin((((_e6.x * 2.3) + (t_1 * 0.9)) + phase)) * 0.17) + (sin((((_e6.x * 4.1) - (t_1 * 0.7)) + (phase * 1.7))) * 0.075)) + (sin((((_e6.x * 1.1) - (t_1 * 0.5)) + (phase * 0.6))) * 0.12));
            float slope = (((cos((((_e6.x * 2.3) + (t_1 * 0.9)) + phase)) * 0.391) + (cos((((_e6.x * 4.1) - (t_1 * 0.7)) + (phase * 1.7))) * 0.3075)) + (cos((((_e6.x * 1.1) - (t_1 * 0.5)) + (phase * 0.6))) * 0.132));
            float spread = ((s - 0.5) * (0.34 + (0.2 * sin(((_e6.x * 1.3) + (t_1 * 0.4))))));
            y = ((swing * f_5.params.y) + spread);
            float _e146 = y;
            float _e148 = y;
            float _e152 = y;
            y = (_e146 + ((((_e7.y - _e148) * pull) * exp(-(pow(((_e7.y - _e152) * 3.0), 2.0)))) * 0.55));
            float _e165 = y;
            float away = ((abs((_e6.y - _e165)) * _e5) / sqrt((1.0 + (((slope * slope) * f_5.params.y) * f_5.params.y))));
            float core = saturate(((((0.55 * thick) - away) * f_5.box.w) + 0.5));
            float glow = ((0.9 * thick) / (((away * away) * 0.22) + (2.4 * thick)));
            const float4 _e202 = blend(f_5.color1_, f_5.color2_, (s * 2.0));
            const float4 _e208 = blend(_e202, f_5.color3_, ((s * 2.0) - 1.0));
            float3 hue = _e208.xyz;
            float beat = (0.35 + (0.95 * (0.5 + (0.5 * sin((((_e6.x * 3.0) - (t_1 * 1.6)) + (s * 9.0)))))));
            float3 _e228 = light_1;
            light_1 = (_e228 + (((hue * sqrt(hue)) * ((core * 1.5) + (glow * 0.3))) * beat));
        }
    }
    float3 ground = (f_5.color0_.xyz * (1.0 + (0.3 * (0.5 - (f_5.at.y / f_5.box.y)))));
    float3 _e256 = light_1;
    const float3 _e260 = lit_(ground, ((_e256 * ends) * 1.15));
    return float4(_e260, f_5.color0_.w);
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
