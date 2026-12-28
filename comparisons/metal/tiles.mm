// Native control for examples/rhi_probe.rs. One synchronous submission per frame.
#import <Metal/Metal.h>
#import <Foundation/Foundation.h>
#include <algorithm>
#include <chrono>
#include <fstream>
#include <string>
#include <vector>

static const char *source = R"MSL(
#include <metal_stdlib>
using namespace metal;
struct Box { packed_float4 rect, axes; packed_float2 params; packed_float4 fill, stroke; };
struct Vertex { float4 position [[position]]; float2 local; float4 shape [[flat]], fill [[flat]], stroke [[flat]]; };
vertex Vertex vs(uint i [[vertex_id]], uint index [[instance_id]],
                 device const Box *boxes [[buffer(0)]], constant float2 &offset [[buffer(1)]]) {
    Box b=boxes[index];
    float4 rect=b.rect, axes=b.axes;
    float2 p=(float2(i&1u,i>>1u)*2-1)*(rect.zw+1);
    return {float4(rect.xy+axes.xy*p.x+axes.zw*p.y+offset,0,1),p,
            float4(rect.zw,float2(b.params)),b.fill,b.stroke};
}
float dist(float2 p, float2 size, float r) {
    float2 q=abs(p)-size+r;
    return length(max(q,0.f))+min(max(q.x,q.y),0.f)-r;
}
fragment float4 fs(Vertex v [[stage_in]]) {
    float w=v.shape.w, r=v.shape.z, d=dist(v.local,v.shape.xy,r);
    float c=saturate(0.5f-d);
    float4 pixel=v.fill*c;
    if(w>0){
        float inner=w>r ? dist(v.local,v.shape.xy-w,0) : d+w;
        pixel+=(v.stroke-v.fill*v.stroke.a)*saturate(c-saturate(0.5f-inner));
    }
    return pixel;
}
)MSL";

int main() { @autoreleasepool {
    auto device=MTLCreateSystemDefaultDevice();
    auto queue=[device newCommandQueue];
    NSError *error=nil;
    auto lib=[device newLibraryWithSource:@(source) options:nil error:&error];
    if(!lib){ NSLog(@"%@",error); return 1; }
    auto spec=[MTLRenderPipelineDescriptor new];
    spec.vertexFunction=[lib newFunctionWithName:@"vs"];
    spec.fragmentFunction=[lib newFunctionWithName:@"fs"];
    auto color=spec.colorAttachments[0];
    color.pixelFormat=MTLPixelFormatRGBA8Unorm;
    color.blendingEnabled=YES;
    color.destinationRGBBlendFactor=color.destinationAlphaBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
    auto pipeline=[device newRenderPipelineStateWithDescriptor:spec error:&error];
    if(!pipeline){ NSLog(@"%@",error); return 1; }
    auto desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:color.pixelFormat width:1280 height:800 mipmapped:NO];
    desc.usage=MTLTextureUsageRenderTarget;
    desc.storageMode=MTLStorageModeShared;
    auto texture=[device newTextureWithDescriptor:desc];
    auto pass=[MTLRenderPassDescriptor renderPassDescriptor];
    auto out=pass.colorAttachments[0];
    out.texture=texture;
    out.loadAction=MTLLoadActionClear;
    out.storeAction=MTLStoreActionStore;
    out.clearColor=MTLClearColorMake(0,0,0,1);
    struct Box { float data[18]; };
    auto buffer=[device newBufferWithLength:1000*sizeof(Box) options:MTLResourceStorageModeShared];
    auto boxes=static_cast<Box *>(buffer.contents);
    constexpr float sx=2.f/1280, sy=-2.f/800;
    using Clock=std::chrono::steady_clock;
    for(std::string mode: {"static","group","tiles"}) {
        std::vector<double> samples;
        for(int frame=0;frame<140;frame++) @autoreleasepool {
            auto start=Clock::now();
            if(frame==0 || mode=="tiles") for(int i=0;i<1000;i++){
                float x=53+i%40*30, y=61.5f+i/40*27+(mode=="tiles"?(frame+i)%13:0);
                boxes[i]={{x*sx-1,y*sy+1,13,11.5,sx,0,0,sy,5,0,.2f,.6f,1,1,0,0,0,0}};
            }
            float offset[]={mode=="group"?(frame%13)*sx:0,0};
            auto commands=[queue commandBuffer];
            auto encoder=[commands renderCommandEncoderWithDescriptor:pass];
            [encoder setRenderPipelineState:pipeline];
            [encoder setVertexBuffer:buffer offset:0 atIndex:0];
            [encoder setVertexBytes:offset length:sizeof(offset) atIndex:1];
            [encoder drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4 instanceCount:1000];
            [encoder endEncoding];
            [commands commit];
            [commands waitUntilCompleted];
            auto elapsed=std::chrono::duration<double,std::milli>(Clock::now()-start).count();
            if(commands.status!=MTLCommandBufferStatusCompleted) return 2;
            if(frame>=20) samples.push_back(elapsed);
            if(frame==0 || frame==13 || frame==19){
                std::vector<char> bytes(1280*800*4);
                [texture getBytes:bytes.data() bytesPerRow:5120 fromRegion:MTLRegionMake2D(0,0,1280,800) mipmapLevel:0];
                std::ofstream file("target/sprint/metal-"+mode+"-"+std::to_string(frame)+".rgba",std::ios::binary);
                if(!file.write(bytes.data(),bytes.size())) return 3;
            }
        }
        std::sort(samples.begin(),samples.end());
        printf("metal,%s,%.6f,%.6f\n",mode.c_str(),samples[59],samples[113]);
    }
    return 0;
}}
