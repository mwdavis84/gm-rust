// Run with Node from the repo root after downloading the GeoJSON layers in docs/media.md.
const fs = require('node:fs');
const scale = 32, width = scale * 360, height = scale * 180;
const pixels = Buffer.alloc(width * height);
const read = layer => JSON.parse(fs.readFileSync('target/' + layer + '.geojson')).features;
function draw(geometry, color) {
    const { type, coordinates } = geometry;
    if (type.startsWith('Multi')) {
        for (const part of coordinates) draw({ type: type.slice(5), coordinates: part }, color);
        return;
    }
    const fill = type === 'Polygon';
    const edges = new Map();
    for (const path of fill ? coordinates : [coordinates]) {
        let prev;
        for (const [lng, lat] of path) {
            const x = (lng + 180) * scale, y = (90 - lat) * scale;
            if (prev) {
                const [a,b] = prev;
                if (fill) {
                    for (let j = Math.ceil(Math.min(y,b)); j < Math.max(y,b); j++) {
                        if (!edges.has(j)) edges.set(j, []);
                        edges.get(j).push(Math.ceil(a + (j-b)*(x-a)/(y-b)));
                    }
                } else {
                    const steps = Math.ceil(Math.max(Math.abs(x-a), Math.abs(y-b)));
                    for (let i = 0; i < steps; i++) {
                        const index = Math.round(b+(y-b)*i/steps)*width + Math.round(a+(x-a)*i/steps);
                        if (pixels[index]) pixels[index] = color;
                    }
                }
            }
            prev = [x,y];
        }
    }
    for (const [row, xs] of edges) {
        xs.sort((a,b) => a-b);
        for (let k = 1; k < xs.length; k += 2)
            pixels.fill(color, row*width + xs[k-1], row*width + xs[k]);
    }
}
for (const [layer,color] of [['land',1],['lakes',0],['rivers_lake_centerlines',2],
    ['detail-roads',3],['admin_1_states_provinces_lines',4],['admin_0_boundary_lines_land',5]]) {
    for (const f of read(layer)) {
        if (color === 3 && (f.properties.featurecla !== 'Road' || f.properties.scalerank > 7)) continue;
        draw(f.geometry,color);
    }
}
// Row offsets followed by runs of (exclusive end column, palette index).
const data = Buffer.alloc(16 * 1024 * 1024);
let offset = (height+1)*4;
for (let y = 0; y < height; y++) {
    data.writeUInt32LE(offset, y*4);
    const row = pixels.subarray(y*width, (y+1)*width);
    for (let x = 1; x <= width; x++) {
        if (row[x] === row[x-1]) continue;
        data.writeUInt16LE(x,offset);
        data[offset+2] = row[x-1];
        offset += 3;
    }
}
data.writeUInt32LE(offset,height*4);
fs.writeFileSync('target/regions.bin',data.subarray(0,offset));
const cities = read('detail-populated_places_simple').sort((a,b) => b.properties.pop_max-a.properties.pop_max);
fs.writeFileSync('target/cities.tsv', cities.map(({geometry:{coordinates:[x,y]},properties:{name}}) =>
    [x.toFixed(3),y.toFixed(3),name].join('\t')).join('\n')+'\n');

// Index road sections in one-degree cells. Coordinates are signed offsets
// from the cell origin in 1/10000 of a degree. Repeat crossing segments.
const cells = new Map();
for (const f of read('detail-roads')) {
    if (f.properties.featurecla !== 'Road') continue;
    const name = String(f.properties.name ?? '');
    const route = /^\d{1,4}$/.test(name) ? Number(name) : 0;
    for (const points of f.geometry.type === 'LineString' ? [f.geometry.coordinates] : f.geometry.coordinates) {
        let previous = new Map();
        for (let i = 1; i < points.length; i++) {
            const [x, y] = points[i-1], [u, v] = points[i];
            if (Math.abs(x-u)>1 || Math.abs(y-v)>1) { previous.clear(); continue; }
            const active = new Map();
            for (let a=Math.floor(Math.min(x,u)); a<=Math.floor(Math.max(x,u)); a++)
                for (let b=Math.floor(Math.min(y,v)); b<=Math.floor(Math.max(y,v)); b++) {
                    const id = (b+90)*360+a+180;
                    const point = (px,py) => [Math.round((px-a)*10000), Math.round((py-b)*10000)];
                    let part = previous.get(id);
                    if (!part || part.length >= 500) {
                        if (!cells.has(id)) cells.set(id,[]);
                        part = [route,...point(x,y)];
                        cells.get(id).push(part);
                    }
                    part.push(...point(u,v));
                    active.set(id,part);
                }
            previous = active;
        }
    }
}
const roads = Buffer.alloc(12*1024*1024);
let pos = (360*180+1)*4;
for(let i=0;i<360*180;i++){
    roads.writeUInt32LE(pos,i*4);
    for(const [route,...coords] of cells.get(i) ?? []){
        roads.writeUInt16LE(route,pos);
        roads[pos+2] = coords.length/2;
        pos+=3;
        for(const x of coords){ roads.writeInt16LE(x,pos);pos+=2; }
    }
}
roads.writeUInt32LE(pos,360*180*4);
fs.writeFileSync('target/roads.bin',roads.subarray(0,pos));
