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

float coverage(Fill f_3, float2 right, float2 down)
{
    float across_edge = (float)0;
    float2 on_axis = (float2)0;
    float2 across = (float2)0;
    bool local = (bool)0;

    float2 half_ = (0.5 * f_3.box.xy);
    float2 q = ((abs((f_3.at - half_)) - half_) + (f_3.box.z).xx);
    float edge = ((length(max(q, (0.0).xx)) + min(max(q.x, q.y), 0.0)) - f_3.box.z);
    across_edge = f_3.box.w;
    on_axis = f_3.box.ww;
    if ((f_3.box.w <= 0.0)) {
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

float4 paint(Fill f_4)
{
    float3 color = (float3)0;
    int k = int(0);

    float t_1 = (f_4.moment.x * 0.2);
    const float2 _e5 = middle(f_4);
    float down_1 = (f_4.at.y / f_4.box.y);
    float sun = length((_e5 - float2(0.32, -0.34)));
    const float4 _e22 = blend(f_4.color0_, f_4.color1_, ((down_1 * 0.9) + 0.1));
    color = _e22.xyz;
    float3 _e25 = color;
    const float3 _e36 = lit_(_e25, ((f_4.color3_.xyz * exp(((-(sun) * sun) * 9.0))) * 0.55));
    color = _e36;
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e160 = k;
            k = asint(asuint(_e160) + asuint(int(1)));
        }
        loop_init = false;
        int _e39 = k;
        if ((_e39 < int(5))) {
        } else {
            break;
        }
        {
            int _e42 = k;
            float s = (float(_e42) / 4.0);
            float x = ((_e5.x * (1.5 - (0.5 * s))) + (s * 5.3));
            float ridge = ((sin((((x * 1.9) + (t_1 * (0.5 + s))) + (s * 4.0))) * 0.105) + (sin((((x * 3.3) - (t_1 * (0.4 + (0.5 * s)))) + (s * 9.0))) * 0.04));
            float top = ((-0.17 + (s * 0.44)) - (ridge * f_4.params.y));
            float inside = (_e5.y - top);
            const float _e92 = unit(f_4);
            float edge_1 = saturate(((((inside * _e92) * f_4.box.w) * 0.5) + 0.5));
            float falls = exp(((-(max(inside, 0.0)) * (7.5 - (3.0 * s))) / max(f_4.params.w, 0.05)));
            float soft = (0.5 + (0.5 * sin((((x * 5.1) + (inside * 13.0)) - (t_1 * 1.1)))));
            const float4 _e135 = blend(f_4.color1_, f_4.color2_, (0.25 + (0.75 * s)));
            float3 hill = _e135.xyz;
            float3 shade = (hill * (0.42 + ((0.26 * soft) * falls)));
            const float4 _e149 = blend(f_4.color2_, f_4.color3_, (0.55 - (0.35 * s)));
            const float3 _e157 = lit_(shade, ((_e149.xyz * falls) * (1.0 - (0.3 * s))));
            float3 _e158 = color;
            color = lerp(_e158, _e157, edge_1);
        }
    }
    float3 _e163 = color;
    return float4(_e163, f_4.color0_.w);
}

float4 fill(FragmentInput_fill fragmentinput_fill) : SV_Target0
{
    Fill told = { fragmentinput_fill.pos, fragmentinput_fill.at, fragmentinput_fill.box, fragmentinput_fill.moment, fragmentinput_fill.params, fragmentinput_fill.color0_, fragmentinput_fill.color1_, fragmentinput_fill.color2_, fragmentinput_fill.color3_, fragmentinput_fill.cut, fragmentinput_fill.opacity };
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
