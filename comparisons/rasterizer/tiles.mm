#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <ImageIO/ImageIO.h>
#import <CoreServices/CoreServices.h>
#include <algorithm>
#include <chrono>
#include <unordered_map>
#include "Rasterizer.hpp"
#include "RasterizerRenderer.hpp"
#include "upstream.hpp"

int main() { @autoreleasepool {
    Offscreen gpu;
    if(!gpu.init(shader,1280,800)) return 1;
    fprintf(stderr,"%s\n",gpu.device.name.UTF8String);
    RenderBuffer buffers[2];
    for(auto &b:buffers) b.device=gpu.device;
    RasterizerRenderer renderer;
    Ra::Path tile;
    tile->addRoundedRect({0,0,26,23},5,5);
    for(int n:{100,1000}) for(int kind=0;kind<3;kind++) {
        const char *label=kind==0?"Static":kind==1?"Group":"Tiles";
        Ra::SceneRef scene;
        for(int i=0;i<n;i++) {
            Ra::Transform m;
            m.tx=40+i%40*30; m.ty=50+i/40*27;
            scene->addPath(tile,m,Ra::Color(255,153,174,255),0,0);
        }
        Ra::SceneList list;
        list.params.clearColor=Ra::Color(0,0,0,255);
        list.addScene(scene);
        list.ctm=Ra::Transform(1,0,0,-1,0,800);
        list.prepare();
        std::vector<double> times;
        for(int step=-2;step<140;step++) { @autoreleasepool {
            int frame=step==-2?0:step==-1?60:step+100;
            auto start=std::chrono::steady_clock::now();
            float dy=12.f*(1.f-abs(frame%120-60)/60.f);
            if(kind==1)list.ctm.ty=800-dy;
            if(kind==2)scene->update(0,n,[dy](size_t i,Ra::Draw &d){
                d.ctm.ty=50+i/40*27+(i%2?12.f-dy:dy);
                return true;
            });
            auto *buffer=&buffers[(step+2)%2];
            renderer.renderList(list,1.f,1280,800,buffer);
            auto cb=gpu.encode(buffer);
            [cb commit]; [cb waitUntilCompleted];
            auto elapsed=std::chrono::duration<double,std::milli>(std::chrono::steady_clock::now()-start).count();
            if(cb.status!=MTLCommandBufferStatusCompleted)return 2;
            if(step>=20)times.push_back(elapsed);
            if(step<0){
                char file[128];
                snprintf(file,sizeof(file),"target/sprint/ra-%d-%s-%d.png",n,label,frame);
                if(!gpu.writePNG(file))return 3;
            }
        }}
        std::sort(times.begin(),times.end());
        printf("%d,%s,rasterizer,%.3f,%.3f\n",n,label,times[59],times[113]);
    }
    return 0;
}}
