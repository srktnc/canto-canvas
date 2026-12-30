// A single cooperative group compacts in painter's order. Atomic append from
// independent groups would change translucent overlap and break compositing.
struct Tile { bounds: vec4f, premultiplied: vec4f }
@group(0) @binding(0) var<storage, read> tiles: array<Tile>;
@group(0) @binding(1) var<storage, read_write> order: array<u32>;
@group(0) @binding(2) var<storage, read_write> args: vec4u;
var<workgroup> keep:array<u32,64>;
@compute @workgroup_size(64)
fn cull(@builtin(local_invocation_index) lane:u32){
    var count=0u;
    let n=arrayLength(&tiles);
    for(var first=0u;first<n;first+=64u){
        let id=first+lane;
        let r=tiles[min(id,n-1u)].bounds;
        keep[lane]=select(0u,1u,id<n && all(r.xy<vec2f(1.)) && all(r.zw>vec2f(-1.)));
        workgroupBarrier();
        if lane==0u{
            for(var j=0u;j<64u;j++){
                if keep[j]!=0u{
                    order[count]=first+j;
                    count+=1u;
                }
            }
        }
        workgroupBarrier();
    }
    if lane==0u{args=vec4u(4,count,0,0);}
}
