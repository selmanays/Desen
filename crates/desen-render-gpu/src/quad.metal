#include <metal_stdlib>
using namespace metal;

// All positions come from the Frame and the accumulated layer matrix.
struct Params {
    float4 inverse0, inverse1, inverse2;
    float4 bounds, source, source_scale, color, radius_x, radius_y;
    uint4 size; // target width/height and this dispatch's device origin
    uint4 options; // 0: smooth, 1: pixelated
};
float2 local_point(float2 device_point,constant Params& p) {
    float3 v=float3(device_point,1.0);
    float w=dot(p.inverse2.xyz,v);
    if(w<=0.0)return float2(INFINITY);
    return float2(dot(p.inverse0.xyz,v),dot(p.inverse1.xyz,v))/w;
}
bool rounded_inside(float2 v,constant Params& p) {
    float2 lo=p.bounds.xy,hi=lo+p.bounds.zw;
    if(any(v<lo)||any(v>=hi))return false;
    for(uint corner=0;corner<4;corner++) {
        float2 r=float2(p.radius_x[corner],p.radius_y[corner]);
        if(any(r<=0.0))continue;
        bool left=corner==0||corner==3,top=corner<2;
        float2 center=float2(left?lo.x+r.x:hi.x-r.x,top?lo.y+r.y:hi.y-r.y);
        bool side_x=left?v.x<center.x:v.x>center.x;
        bool side_y=top?v.y<center.y:v.y>center.y;
        float2 delta=(v-center)/r;
        if(side_x&&side_y&&dot(delta,delta)>1.0)return false;
    }
    return true;
}
float coverage(uint2 pixel,constant Params& p) {
    float sum=0.0;
    for(uint y=0;y<4;y++)for(uint x=0;x<4;x++)sum+=rounded_inside(local_point(float2(pixel)+(float2(x,y)+0.5)/4.0,p),p)?1.0:0.0;
    return sum/16.0;
}
float4 over(float4 s,float4 d){return s+d*(1.0-s.a);}
kernel void clear_target(texture2d<float,access::write> target[[texture(0)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],uint2 id[[thread_position_in_grid]]) {
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;target.write(float4(0.0),pixel);knockout.write(float4(0.0),pixel);
}
kernel void solid_quad(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],uint2 id[[thread_position_in_grid]]) {
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float c=coverage(pixel,p);if(c==0.0)return;
    target.write(over(p.color*c,target.read(pixel)),pixel);
    knockout.write(float4(knockout.read(pixel).x*(1.0-p.color.a*c)),pixel);
}
float2 image_point(float2 device_point,constant Params& p){
    float2 delta=local_point(device_point,p)-p.bounds.xy;
    if(p.options.y==1u)return p.source.xy+delta*p.source_scale.xy;
    return p.source.xy+delta/p.bounds.zw*p.source.zw;
}
float4 sample_image(texture2d<float,access::sample> image,float2 at,constant Params& p) {
    if(p.options.y==1u){
        float2 limits=float2(image.get_width(),image.get_height());
        float2 wrapped=fmod(at,limits);wrapped+=select(float2(0.0),limits,wrapped<0.0);
        if(p.options.x==1u)return image.read(uint2(floor(wrapped)));
        constexpr sampler repeated(coord::normalized,address::repeat,filter::linear);
        return image.sample(repeated,wrapped/limits);
    }
    float2 lo=p.source.xy,hi=lo+p.source.zw;
    float2 limits=float2(image.get_width(),image.get_height());
    float2 first=clamp(floor(lo),float2(0.0),limits-1.0);
    float2 last=clamp(ceil(hi)-1.0,first,limits-1.0);
    if(p.options.x==1)return image.read(uint2(clamp(floor(at),first,last)));
    constexpr sampler linear(coord::normalized,address::clamp_to_edge,filter::linear);
    return image.sample(linear,clamp(at,first+0.5,last+0.5)/limits);
}
float periodic_weight(float start,float span,uint cell,uint side){
    float period=float(side);if(!isfinite(span))return 1.0/period;
    float phase=fmod(start,period);if(phase<0.0)phase+=period;
    float rem=fmod(span,period),lo=float(cell),hi=lo+1.0,tail=max(0.0,phase+rem-period);
    float residual=max(0.0,min(phase+rem,min(period,hi))-max(phase,lo))+max(0.0,min(tail,hi)-lo);
    return (1.0-rem/span)/period+residual/span;
}
uint4 periodic_ranges(float start,float span,uint side){
    float period=float(side);if(!isfinite(span)||span>=period)return uint4(0u,side,0u,0u);
    float phase=fmod(start,period);if(phase<0.0)phase+=period;float end=phase+span;
    return uint4(uint(floor(phase)),uint(ceil(min(end,period))),0u,uint(ceil(max(0.0,end-period))));
}
float4 periodic_area(texture2d<float,access::sample> image,float2 pixel,constant Params& p){
    float2 a=image_point(pixel,p),b=image_point(pixel+float2(1.0,0.0),p);
    float2 c=image_point(pixel+float2(0.0,1.0),p),d=image_point(pixel+1.0,p);
    float2 lo=min(min(a,b),min(c,d)),hi=max(max(a,b),max(c,d));float2 span=hi-lo;
    if(all(isfinite(a))&&all(isfinite(b))&&all(isfinite(c))&&all(isfinite(d))){
        if((distance(a,b)<=1.0&&distance(a,c)<=1.0)||any(span<=0.0))return sample_image(image,image_point(pixel+0.5,p),p);
    }else{lo=0.0;span=INFINITY;}
    uint4 xr=periodic_ranges(lo.x,span.x,image.get_width()),yr=periodic_ranges(lo.y,span.y,image.get_height());
    float4 sum=0.0;
    for(uint ys=0u;ys<2u;ys++)for(uint y=yr[ys*2u];y<yr[ys*2u+1u];y++){
        float wy=periodic_weight(lo.y,span.y,y,image.get_height());
        for(uint xs=0u;xs<2u;xs++)for(uint x=xr[xs*2u];x<xr[xs*2u+1u];x++)
            sum+=image.read(uint2(x,y))*wy*periodic_weight(lo.x,span.x,x,image.get_width());
    }
    return sum;
}
kernel void image_quad(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::sample> image[[texture(1)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],uint2 id[[thread_position_in_grid]]) {
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float c=coverage(pixel,p);if(c==0.0)return;
    float2 at=image_point(float2(pixel)+0.5,p);
    float4 color=sample_image(image,at,p);
    if(p.options.y==1u&&p.options.x==0u)color=periodic_area(image,float2(pixel),p);
    if(p.options.x==0&&p.options.y==0) {
        float2 a=image_point(float2(pixel),p),b=image_point(float2(pixel)+float2(1.0,0.0),p);
        float2 d=image_point(float2(pixel)+float2(0.0,1.0),p),e=image_point(float2(pixel)+1.0,p);
        if(all(isfinite(a))&&all(isfinite(b))&&all(isfinite(d))&&all(isfinite(e))&&(distance(a,b)>1.0||distance(a,d)>1.0)) {
            // Area averaging; source crop bounds exclude neighboring atlas entries.
            float2 lo=max(min(min(a,b),min(d,e)),max(p.source.xy,float2(0.0)));
            float2 hi=min(max(max(a,b),max(d,e)),min(p.source.xy+p.source.zw,float2(image.get_width(),image.get_height())));
            float4 sum=0.0;float weight=0.0;
            for(uint y=uint(max(0.0,floor(lo.y)));y<uint(max(0.0,ceil(hi.y)));y++)for(uint x=uint(max(0.0,floor(lo.x)));x<uint(max(0.0,ceil(hi.x)));x++) {
                float2 extent=max(float2(0.0),min(hi,float2(x+1,y+1))-max(lo,float2(x,y)));
                float area=extent.x*extent.y;sum+=image.read(uint2(x,y))*area;weight+=area;
            }
            if(weight>0.0)color=sum/weight;
        }
    }
    target.write(over(color*c,target.read(pixel)),pixel);
    knockout.write(float4(knockout.read(pixel).x*(1.0-color.a*c)),pixel);
}

// These passes operate on actual isolated layer targets, in device pixels.
// Clipping is applied after the layer's ordered parts, before its mask and
// final whole-group opacity; no primitive receives a per-part group alpha.
kernel void clip_layer(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],uint2 id[[thread_position_in_grid]]) {
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float c=coverage(pixel,p);target.write(target.read(pixel)*c,pixel);
    knockout.write(float4(knockout.read(pixel).x*c),pixel);
}
kernel void opacity_layer(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],uint2 id[[thread_position_in_grid]]) {
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float opacity=clamp(p.color.x,0.0,1.0);target.write(target.read(pixel)*opacity,pixel);
    knockout.write(float4(knockout.read(pixel).x*opacity),pixel);
}
kernel void mask_layer(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::read> mask[[texture(1)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],uint2 id[[thread_position_in_grid]]) {
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float alpha=mask.read(pixel).a;target.write(target.read(pixel)*alpha,pixel);
    knockout.write(float4(knockout.read(pixel).x*alpha),pixel);
}
float blend_lum(float3 c){return dot(c,float3(0.3,0.59,0.11));}
float blend_sat(float3 c){return max(max(c.x,c.y),c.z)-min(min(c.x,c.y),c.z);}
float3 blend_clip_color(float3 c){
    float l=blend_lum(c),n=min(min(c.x,c.y),c.z),x=max(max(c.x,c.y),c.z);
    if(n<0.0&&l!=n)c=l+(c-l)*l/(l-n);
    if(x>1.0&&x!=l)c=l+(c-l)*(1.0-l)/(x-l);
    return c;
}
float3 blend_set_lum(float3 c,float l){return blend_clip_color(c+(l-blend_lum(c)));}
float3 blend_set_sat(float3 c,float s){
    uint3 indices=uint3(0,1,2);uint t;
    if(c[indices.x]>c[indices.y]){t=indices.x;indices.x=indices.y;indices.y=t;}
    if(c[indices.y]>c[indices.z]){t=indices.y;indices.y=indices.z;indices.z=t;}
    if(c[indices.x]>c[indices.y]){t=indices.x;indices.x=indices.y;indices.y=t;}
    float3 out=0.0;
    if(c[indices.z]>c[indices.x]){out[indices.y]=(c[indices.y]-c[indices.x])*s/(c[indices.z]-c[indices.x]);out[indices.z]=s;}
    return out;
}
float blend_hard_light(float b,float s){return s<=0.5?2.0*b*s:b+(2.0*s-1.0)-b*(2.0*s-1.0);}
float blend_channel(float b,float s,uint mode){
    switch(mode){
        case 1:return b*s;
        case 2:return b+s-b*s;
        case 3:return blend_hard_light(s,b);
        case 4:return min(b,s);
        case 5:return max(b,s);
        case 6:return b==0.0?0.0:(s>=1.0?1.0:min(1.0,b/(1.0-s)));
        case 7:return b>=1.0?1.0:(s==0.0?0.0:1.0-min(1.0,(1.0-b)/s));
        case 8:return blend_hard_light(b,s);
        case 9:{if(s<=0.5)return b-(1.0-2.0*s)*b*(1.0-b);float d=b<=0.25?((16.0*b-12.0)*b+4.0)*b:sqrt(b);return b+(2.0*s-1.0)*(d-b);}
        case 10:return abs(b-s);
        case 11:return b+s-2.0*b*s;
        default:return s;
    }
}
float3 blend_colors(float3 b,float3 s,uint mode){
    switch(mode){
        case 12:return blend_set_lum(blend_set_sat(s,blend_sat(b)),blend_lum(b));
        case 13:return blend_set_lum(blend_set_sat(b,blend_sat(s)),blend_lum(b));
        case 14:return blend_set_lum(s,blend_lum(b));
        case 15:return blend_set_lum(b,blend_lum(s));
        default:return float3(blend_channel(b.x,s.x,mode),blend_channel(b.y,s.y,mode),blend_channel(b.z,s.z,mode));
    }
}
kernel void composite_layer(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::read> source[[texture(1)]],texture2d<float,access::read_write> knockout[[texture(2)]],texture2d<float,access::read> source_knockout[[texture(3)]],constant Params& p[[buffer(0)]],uint2 id[[thread_position_in_grid]]) {
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float opacity=clamp(p.color.x,0.0,1.0);
    float4 s=source.read(pixel)*opacity,b=target.read(pixel);
    float replacement=clamp(s.a+source_knockout.read(pixel).x*opacity,s.a,1.0);
    float excess=(replacement-s.a)+knockout.read(pixel).x*(1.0-replacement);
    knockout.write(float4(max(0.0,excess)),pixel);
    if(p.options.x==0){target.write(s+b*(1.0-replacement),pixel);return;}
    float3 us=s.a>0.0?min(s.rgb/s.a,float3(1.0)):float3(0.0);
    float3 ub=b.a>0.0?min(b.rgb/b.a,float3(1.0)):float3(0.0);
    float alpha=s.a+b.a*(1.0-replacement);
    float3 rgb=s.rgb*(1.0-b.a)+b.rgb*(1.0-replacement)+s.a*b.a*blend_colors(ub,us,p.options.x);
    target.write(float4(clamp(rgb,float3(0.0),float3(alpha)),alpha),pixel);
}
struct FilterMatrix{float4 row0,row1,row2;};
kernel void filter_layer(texture2d<float,access::read_write> target[[texture(0)]],constant Params& p[[buffer(0)]],device const FilterMatrix* matrices[[buffer(1)]],uint2 id[[thread_position_in_grid]]){
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float4 value=target.read(pixel);if(value.a==0.0){target.write(float4(0.0),pixel);return;}
    float3 rgb=value.rgb/value.a;
    for(uint i=0;i<p.options.x;i++){
        float4 v=float4(rgb,1.0);FilterMatrix m=matrices[i];
        rgb=clamp(float3(dot(m.row0,v),dot(m.row1,v),dot(m.row2,v)),float3(0.0),float3(1.0));
    }
    target.write(float4(rgb*value.a,value.a),pixel);
}

// Finite Gaussian taps sample actual premultiplied source pixels. A float
// intermediate keeps the first axis unquantized; only axis two writes RGBA8.
inline float4 gaussian_texel(texture2d<float,access::read> source,int2 at){
    if(any(at<0)||uint(at.x)>=source.get_width()||uint(at.y)>=source.get_height())return 0.0;
    return source.read(uint2(at));
}
inline float4 gaussian_sample(texture2d<float,access::read> source,float2 point){
    int2 low=int2(floor(point));float2 fraction=point-float2(low);
    return mix(mix(gaussian_texel(source,low),gaussian_texel(source,low+int2(1,0)),fraction.x),mix(gaussian_texel(source,low+int2(0,1)),gaussian_texel(source,low+int2(1,1)),fraction.x),fraction.y);
}
// Both reach discovery and paint use these exact global pixel-center taps.
// Return0 is genuinely behind a receiving/forward plane;2 is native range.
uint projective_sample(float2 pixel,float offset,constant Params& p,thread float2& point) {
    float3 device_point=float3(pixel+0.5,1.0);
    float inverse_w=dot(p.inverse2.xyz,device_point);
    if(!isfinite(inverse_w))return 2;
    if(inverse_w<=0.0)return 0;
    float2 local_position=float2(dot(p.inverse0.xyz,device_point),dot(p.inverse1.xyz,device_point))/inverse_w+p.source.xy*offset;
    if(!all(isfinite(local_position)))return 2;
    float3 value=float3(local_position,1.0);float forward_w=dot(p.radius_y.xyz,value);
    if(!isfinite(forward_w))return 2;
    if(forward_w<=0.0)return 0;
    point=float2(dot(p.bounds.xyz,value),dot(p.radius_x.xyz,value))/forward_w-0.5;
    return all(isfinite(point))?1:2;
}
kernel void projective_reach(constant Params& p[[buffer(0)]],device atomic_uint* reach[[buffer(1)]],uint2 id[[thread_position_in_grid]]) {
    if(any(id>=p.size.xy))return;
    float2 pixel=float2(id)+p.color.xy;
    int radius=int(p.options.x);
    for(int offset=-radius;offset<=radius;offset++) {
        float2 point;uint status=projective_sample(pixel,float(offset),p,point);
        if(status==0)continue;
        if(status==2) {atomic_store_explicit(&reach[2],1,memory_order_relaxed);continue;}
        float2 low=floor(point),value=ceil(max(abs(low-pixel),abs(low+1.0-pixel)));
        if(!all(isfinite(value))||any(value>=float(~0u))) {atomic_store_explicit(&reach[2],1,memory_order_relaxed);continue;}
        uint2 required=uint2(value);
        atomic_fetch_max_explicit(&reach[0],required.x,memory_order_relaxed);
        atomic_fetch_max_explicit(&reach[1],required.y,memory_order_relaxed);
    }
}

kernel void gaussian_layer(texture2d<float,access::write> target[[texture(0)]],texture2d<float,access::read> source[[texture(1)]],texture2d<float,access::read_write> knockout[[texture(2)]],texture2d<float,access::read> source_knockout[[texture(3)]],constant Params& p[[buffer(0)]],device const float* weights[[buffer(1)]],uint2 id[[thread_position_in_grid]]){
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    if(p.options.y==1) {
        float4 sum=0.0;float excess=0.0;int radius=int(p.options.x);
        float2 world=float2(pixel)+p.color.xy;
        for(int offset=-radius;offset<=radius;offset++) {
            float2 point;if(projective_sample(world,float(offset),p,point)!=1)continue;
            point-=p.color.xy;float weight=weights[uint(offset)+p.options.x];
            sum+=gaussian_sample(source,point)*weight;
            excess+=gaussian_sample(source_knockout,point).x*weight;
        }
        target.write(sum,pixel);knockout.write(float4(clamp(excess,0.0,1.0)),pixel);return;
    }
    float2 center=float2(pixel),direction=p.source.xy;
    float first=-float(p.options.x),last=float(p.options.x);
    float2 side=float2(source.get_width(),source.get_height());
    // Derive the useful tap interval from the real source extent. Large
    // kernels never loop through taps whose bilinear support is all zero.
    for(uint axis=0;axis<2;axis++)if(direction[axis]!=0.0){
        float lo=(-1.0-center[axis])/direction[axis],hi=(side[axis]-center[axis])/direction[axis];
        first=max(first,min(lo,hi));last=min(last,max(lo,hi));
    }
    int begin=int(ceil(first)),end=int(floor(last));float4 sum=0.0;float excess=0.0;
    for(int offset=begin;offset<=end;offset++) {
        float2 point=center+direction*float(offset);float weight=weights[uint(offset)+p.options.x];
        sum+=gaussian_sample(source,point)*weight;
        excess+=gaussian_sample(source_knockout,point).x*weight;
    }
    target.write(sum,pixel);knockout.write(float4(clamp(excess,0.0,1.0)),pixel);
}

// Backdrop reads the already-painted parent before later child parts.
kernel void backdrop_layer(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::read> source[[texture(1)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],uint2 id[[thread_position_in_grid]]) {
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float c=coverage(pixel,p);if(c==0.0)return;
    float4 value=source.read(pixel);
    if(value.a>0.0) {
        float3 rgb=value.rgb/value.a;
        float luminance=dot(rgb,float3(0.2126,0.7152,0.0722));
        rgb=clamp(luminance+(rgb-luminance)*p.color.x,float3(0.0),float3(1.0));
        value.rgb=rgb*value.a;
    }
    float excess=c*(1.0-value.a)+knockout.read(pixel).x*(1.0-c);
    target.write(value*c+target.read(pixel)*(1.0-c),pixel);
    knockout.write(float4(clamp(excess,0.0,1.0)),pixel);
}



// Prepared directed edges are geometry, never CPU-rasterized colors or masks.
bool edge_inside(float2 p,device const float4* data,uint start,uint count,bool evenodd){
    int winding=0;
    for(uint i=0;i<count;i++){
        float4 e=data[start+i];
        bool up=e.y<=p.y&&e.w>p.y,down=e.w<=p.y&&e.y>p.y;
        if((up||down)&&e.x+(p.y-e.y)*(e.z-e.x)/(e.w-e.y)<p.x)winding+=up?1:-1;
    }
    return evenodd?(abs(winding)%2)!=0:winding!=0;
}
// Decode finite positive float geometry without touching subnormal arithmetic.
void dash_binary(float x,thread float& mantissa,thread int& exponent){
    uint bits=as_type<uint>(x),e=(bits>>23)&255u,part=bits&0x7fffffu;
    if(e==0u){if(part==0u){mantissa=0.0;exponent=0;return;}uint top=31u-clz(part);mantissa=float(part)/float(1u<<top);exponent=int(top)-149;}
    else{mantissa=1.0+float(part)/8388608.0;exponent=int(e)-127;}
}
// Binary long reduction is bounded by the f32 representation's exponent
// width, never the number of authored dash repetitions. Every intermediate
// mantissa stays below twice the normal period mantissa.
float dash_period_phase(float x,float period_mantissa,int period_exponent){
    if(as_type<uint>(x)==0u)return 0.0;float r;int exponent;dash_binary(x,r,exponent);
    if(exponent<period_exponent)return ldexp(r/period_mantissa,exponent-period_exponent);
    for(int bit=exponent;bit>=period_exponent;bit--){if(r>=period_mantissa)r-=period_mantissa;if(bit>period_exponent)r+=r;}
    return r/period_mantissa;
}
float dash_unit(float x){return x-floor(x);}
float dash_bounded_ratio(float x,float period_mantissa,int period_exponent){
    if(as_type<uint>(x)==0u)return 0.0;float m;int e;dash_binary(x,m,e);
    if(e>period_exponent||(e==period_exponent&&m>=period_mantissa))return 1.0;
    return ldexp(m/period_mantissa,e-period_exponent);
}
float dash_off_at(float phase,float extension,uint count,device const float4* lengths){
    float at=0.0,off=0.0;
    for(uint i=0;i<count;i++){float length=lengths[i].x;if((i&1)!=0&&extension<length*0.5){float lo=at+extension,hi=at+length-extension;off+=clamp(phase-lo,0.0,hi-lo);}at+=length;}
    return off;
}
float dash_off_arc(float start,float span,float extension,uint count,device const float4* lengths){
    float end=start+span;
    return dash_off_at(min(end,1.0),extension,count,lengths)-dash_off_at(start,extension,count,lengths)+dash_off_at(max(end-1.0,0.0),extension,count,lengths);
}
float dash_phase(float phase,float span,float normal,uint4 header,float4 values,device const float4* lengths){
    float h=values.x*0.5;float extension=header.w==0?0.0:(header.w==2?h:(h>0.0?h*sqrt(max(0.0,1.0-(normal/h)*(normal/h))):0.0));
    float pm=values.y;int pe=as_type<int>(values.w);float extension_unit=dash_bounded_ratio(extension,pm,pe);
    phase=dash_unit(phase+values.z);
    if(span>0.0){
        float sm;int se;dash_binary(span,sm,se);float start=dash_unit(phase-dash_period_phase(span,pm,pe+1));
        if(se<pe||(se==pe&&sm<pm)){
            float unit_span=ldexp(sm/pm,se-pe);
            if(unit_span>0.0)return clamp(1.0-dash_off_arc(start,unit_span,extension_unit,header.z,lengths)/unit_span,0.0,1.0);
        }else{
            float residual=dash_period_phase(span,pm,pe),period_over_span=ldexp(pm/sm,pe-se);
            float off=dash_off_at(1.0,extension_unit,header.z,lengths)*(1.0-residual*period_over_span)+dash_off_arc(start,residual,extension_unit,header.z,lengths)*period_over_span;
            return clamp(1.0-off,0.0,1.0);
        }
    }
    float prefix=0.0;for(uint i=0;i<header.z;i++){float length=lengths[i].x;if((i&1)!=0&&phase>=prefix+extension_unit&&phase<prefix+length-extension_unit)return 0.0;prefix+=length;}return 1.0;
}
float dash_coverage(float2 device_point,constant Params& p,device const float4* data){
    uint4 counts=as_type<uint4>(data[0]);uint offset=1+counts.x+counts.y+counts.z+2*counts.w;
    uint4 header=as_type<uint4>(data[offset]);float4 values=data[offset+1];uint footprint_count=as_type<uint>(data[offset+2].x);
    device const float4* contours=data+offset+3;device const float4* segments=contours+2*header.x;device const float4* footprints=segments+2*header.y;device const float4* lengths=footprints+footprint_count;
    float2 at=local_point(device_point,p),dx=local_point(device_point+float2(0.25,0.0),p)-at,dy=local_point(device_point+float2(0.0,0.25),p)-at;
    if(!all(isfinite(at))||!all(isfinite(dx))||!all(isfinite(dy)))return 0.0;
    float result=0.0;
    for(uint c=0;c<header.x;c++){
        uint4 contour=as_type<uint4>(contours[2*c]);float4 point=contours[2*c+1];
        if(!edge_inside(at,footprints,contour.z,contour.w,false))continue;
        uint start=contour.x,count=contour.y;float closest=INFINITY,value=0.0;
        for(uint i=0;i<count;i++){
            float4 segment=segments[2*(start+i)],metric=segments[2*(start+i)+1];float2 d=(segment.zw-segment.xy)/metric.y;
            float along=clamp(dot(at-segment.xy,d),0.0,metric.y);float2 q=at-(segment.xy+along*d);float squared=dot(q,q);
            if(squared<closest){closest=squared;float2 rel=at-segment.xy;float normal=abs(rel.x*d.y-rel.y*d.x);float span=abs(dot(dx,d))+abs(dot(dy,d));float phase=dash_unit(metric.x+dash_period_phase(along,values.y,as_type<int>(values.w)));value=dash_phase(phase,span,normal,header,values,lengths);}
        }
        if(count==0)value=dash_phase(0.0,0.0,distance(at,point.xy),header,values,lengths);
        result=max(result,value);
    }return result;
}
float primitive_coverage(uint2 pixel,constant Params& p,device const float4* data,bool mask_only,bool shadow_clip){
    uint4 counts=as_type<uint4>(data[0]);float covered=0.0;
    for(uint y=0;y<4;y++)for(uint x=0;x<4;x++){
        float2 at=float2(pixel)+(float2(x,y)+0.5)/4.0;
        bool a=edge_inside(at,data,1,counts.x,p.options.x!=0);
        if(shadow_clip){a=edge_inside(at,data,1+counts.x,counts.y,false);if((p.options.y&1)!=0)a=!a;}
        else if(!mask_only){
            if(counts.y!=0)a=a&&edge_inside(at,data,1+counts.x,counts.y,false);
            if(counts.z!=0)a=a&&edge_inside(at,data,1+counts.x+counts.y,counts.z,false);
        }
        covered+=a?(((p.options.w&2)!=0&&!mask_only&&!shadow_clip)?dash_coverage(at,p,data):1.0):0.0;
    }
    return covered/16.0;
}
float4 primitive_color(float2 device_point,constant Params& p,device const float4* data){
    if(p.options.z==0)return p.color;
    uint4 counts=as_type<uint4>(data[0]);if(counts.w==0)return float4(0.0);
    uint start=1+counts.x+counts.y+counts.z;
    float2 at=local_point(device_point,p);float t=0.0;
    if(p.options.z==1){float2 d=p.bounds.zw-p.bounds.xy;float l=dot(d,d);t=l==0.0?INFINITY:dot(at-p.bounds.xy,d)/l;}
    if(p.options.z==2)t=p.bounds.z<=0.0?INFINITY:distance(at,p.bounds.xy)/p.bounds.z;
    if(p.options.z==3){t=atan2(at.x-p.bounds.x,-(at.y-p.bounds.y))/6.2831853071795864769f-p.bounds.z;t-=floor(t);}
    float position=data[start].x;float4 color=data[start+1];if(t<position)return color;
    for(uint i=1;i<counts.w;i++){
        float next=data[start+2*i].x;float4 c=data[start+2*i+1];
        if(t<next){float f=next>position?(t-position)/(next-position):1.0;return mix(color,c,clamp(f,0.0,1.0));}
        position=next;color=c;
    }
    return color;
}
kernel void primitive_paint(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],device const float4* data[[buffer(1)]],uint2 id[[thread_position_in_grid]]){
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float c=primitive_coverage(pixel,p,data,false,false);if(c==0.0)return;
    float4 color=primitive_color(float2(pixel)+0.5,p,data)*c;
    if((p.options.w&1)!=0){target.write(color+target.read(pixel),pixel);knockout.write(float4(0.0),pixel);}
    else{target.write(over(color,target.read(pixel)),pixel);knockout.write(float4(knockout.read(pixel).x*(1.0-color.a)),pixel);}
}
kernel void primitive_mask(texture2d<float,access::write> target[[texture(0)]],texture2d<float,access::write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],device const float4* data[[buffer(1)]],uint2 id[[thread_position_in_grid]]){
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float c=primitive_coverage(pixel,p,data,true,false);target.write(float4(c),pixel);knockout.write(float4(0.0),pixel);
}
kernel void primitive_shadow(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::read> mask[[texture(1)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],device const float4* data[[buffer(1)]],uint2 id[[thread_position_in_grid]]){
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;
    float c=mask.read(pixel).a;if((p.options.y&2)!=0)c=1.0-c;
    c*=primitive_coverage(pixel,p,data,false,true);if(c==0.0)return;
    float4 color=primitive_color(float2(pixel)+0.5,p,data)*c;
    target.write(over(color,target.read(pixel)),pixel);knockout.write(float4(knockout.read(pixel).x*(1.0-color.a)),pixel);
}

// One tile-local owner retains the real 4x4 coverage/color samples across
// ordered draws. Resolution is a separate operation at a paint/effect barrier.
kernel void samples_begin(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],device float4* colors[[buffer(2)]],device float* excess[[buffer(3)]],uint2 id[[thread_position_in_grid]]){
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;uint base=(pixel.y*p.size.x+pixel.x)*16u;
    float4 color=target.read(pixel);float replacement=knockout.read(pixel).x;
    for(uint sample=0;sample<16u;sample++){colors[base+sample]=color;excess[base+sample]=replacement;}
}
kernel void samples_resolve(texture2d<float,access::read_write> target[[texture(0)]],texture2d<float,access::read_write> knockout[[texture(2)]],constant Params& p[[buffer(0)]],device const float4* colors[[buffer(2)]],device const float* excess[[buffer(3)]],uint2 id[[thread_position_in_grid]]){
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;uint base=(pixel.y*p.size.x+pixel.x)*16u;float4 color=0.0;float replacement=0.0;
    for(uint sample=0;sample<16u;sample++){color+=colors[base+sample];replacement+=excess[base+sample];}
    target.write(color/16.0,pixel);knockout.write(float4(replacement/16.0),pixel);
}
kernel void samples_solid(constant Params& p[[buffer(0)]],device float4* colors[[buffer(2)]],device float* excess[[buffer(3)]],uint2 id[[thread_position_in_grid]]){
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;uint base=(pixel.y*p.size.x+pixel.x)*16u;
    for(uint y=0;y<4u;y++)for(uint x=0;x<4u;x++){
        float2 point=float2(pixel)+(float2(x,y)+0.5)/4.0;if(!rounded_inside(local_point(point,p),p))continue;
        uint sample=base+y*4u+x;colors[sample]=over(p.color,colors[sample]);excess[sample]*=1.0-p.color.a;
    }
}
float4 sampled_draw_image(uint2 pixel,texture2d<float,access::sample> image,constant Params& p){
    float2 at=image_point(float2(pixel)+0.5,p);
    float4 color=sample_image(image,at,p);
    if(p.options.y==1u&&p.options.x==0u)color=periodic_area(image,float2(pixel),p);
    if(p.options.x==0&&p.options.y==0) {
        float2 a=image_point(float2(pixel),p),b=image_point(float2(pixel)+float2(1.0,0.0),p);
        float2 d=image_point(float2(pixel)+float2(0.0,1.0),p),e=image_point(float2(pixel)+1.0,p);
        if(all(isfinite(a))&&all(isfinite(b))&&all(isfinite(d))&&all(isfinite(e))&&(distance(a,b)>1.0||distance(a,d)>1.0)) {
            // Area averaging; source crop bounds exclude neighboring atlas entries.
            float2 lo=max(min(min(a,b),min(d,e)),max(p.source.xy,float2(0.0)));
            float2 hi=min(max(max(a,b),max(d,e)),min(p.source.xy+p.source.zw,float2(image.get_width(),image.get_height())));
            float4 sum=0.0;float weight=0.0;
            for(uint y=uint(max(0.0,floor(lo.y)));y<uint(max(0.0,ceil(hi.y)));y++)for(uint x=uint(max(0.0,floor(lo.x)));x<uint(max(0.0,ceil(hi.x)));x++) {
                float2 extent=max(float2(0.0),min(hi,float2(x+1,y+1))-max(lo,float2(x,y)));
                float area=extent.x*extent.y;sum+=image.read(uint2(x,y))*area;weight+=area;
            }
            if(weight>0.0)color=sum/weight;
        }
    }
    return color;
}
kernel void samples_image(texture2d<float,access::sample> image[[texture(1)]],constant Params& p[[buffer(0)]],device float4* colors[[buffer(2)]],device float* excess[[buffer(3)]],uint2 id[[thread_position_in_grid]]){
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;uint base=(pixel.y*p.size.x+pixel.x)*16u,covered=0u;
    for(uint y=0;y<4u;y++)for(uint x=0;x<4u;x++){
        float2 point=float2(pixel)+(float2(x,y)+0.5)/4.0;if(rounded_inside(local_point(point,p),p))covered|=1u<<(y*4u+x);
    }
    if(covered==0u)return;float4 color=sampled_draw_image(pixel,image,p);
    for(uint slot=0;slot<16u;slot++)if((covered&(1u<<slot))!=0u){
        uint sample=base+slot;colors[sample]=over(color,colors[sample]);excess[sample]*=1.0-color.a;
    }
}
kernel void samples_primitive(constant Params& p[[buffer(0)]],device const float4* data[[buffer(1)]],device float4* colors[[buffer(2)]],device float* excess[[buffer(3)]],uint2 id[[thread_position_in_grid]]){
    uint2 pixel=id+p.size.zw;if(any(pixel>=p.size.xy))return;uint base=(pixel.y*p.size.x+pixel.x)*16u,covered=0u;uint4 counts=as_type<uint4>(data[0]);
    for(uint y=0;y<4u;y++)for(uint x=0;x<4u;x++){
        float2 point=float2(pixel)+(float2(x,y)+0.5)/4.0;
        bool inside=edge_inside(point,data,1,counts.x,p.options.x!=0);
        if(counts.y!=0)inside=inside&&edge_inside(point,data,1+counts.x,counts.y,false);
        if(counts.z!=0)inside=inside&&edge_inside(point,data,1+counts.x+counts.y,counts.z,false);
        if(inside)covered|=1u<<(y*4u+x);
    }
    if(covered==0u)return;float4 paint=primitive_color(float2(pixel)+0.5,p,data);
    for(uint slot=0;slot<16u;slot++)if((covered&(1u<<slot))!=0u){
        float2 point=float2(pixel)+(float2(slot%4u,slot/4u)+0.5)/4.0;
        float fraction=(p.options.w&2)!=0?dash_coverage(point,p,data):1.0;float4 color=paint*fraction;
        // Per-side border wedges are real disjoint sample regions. Normal
        // Over at each sample replaces the previous averaged-side workaround.
        uint sample=base+slot;colors[sample]=over(color,colors[sample]);excess[sample]*=1.0-color.a;
    }
}
