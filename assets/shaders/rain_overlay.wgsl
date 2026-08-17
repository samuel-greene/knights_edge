#import bevy_sprite::mesh2d_vertex_output::VertexOutput

// --- CUSTOM CONTROLS ---
const RAIN_SLANT: f32 = 0.3;
const RAIN_INTENSITY: f32 = 0.4;
const RAIN_SPEED: f32 = 1.0;
const PIXEL_SCALE: f32 = 400.0;

struct RainMaterial {
    resolution: vec2<f32>,
    time: f32,
};

@group(2) @binding(0) var<uniform> material: RainMaterial;

fn hash21(p_in: vec2<f32>) -> f32 {
    var p = fract(p_in * vec2<f32>(123.34, 345.45));
    let d = dot(p, p + vec2<f32>(45.32, 45.32));
    p += vec2<f32>(d, d);
    return fract(p.x * p.y);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let iResolution = material.resolution;
    let iTime = material.time;

    // 1. WORLD POSITION OVERRIDE
    // Normalize the world position by screen height to maintain 
    // the same visual size/scale as your previous UV-based version.
    let world_pos = in.world_position.xy / iResolution.y;

    // Discretize the world coordinates to get the pixelated retro look
    var st = floor(world_pos * PIXEL_SCALE) / PIXEL_SCALE;

    // Apply the slant to the coordinate space
    st.x += st.y * RAIN_SLANT;

    // 2. COLUMN-ONLY GRIDDING
    let totalColumns = 70.0;
    
    // We multiply by the aspect ratio here so the columns aren't stretched
    let aspect = iResolution.x / iResolution.y;
    let colScale = st.x * (totalColumns * aspect);
    
    let colID = floor(colScale);
    let localX = fract(colScale);

    // 3. NO-ROW CONTINUOUS MOVEMENT
    let randomSpeed = hash21(vec2<f32>(colID, 1.23)) * 0.6 + 0.4;
    let randomOffset = hash21(vec2<f32>(colID, 4.56)) * 10.0;
    let dropSpacing = hash21(vec2<f32>(colID, 7.89)) * 0.4 + 0.4;

    // Calculate a continuous vertical movement path.
    // Because Bevy's world Y goes UP, we ADD time to make the rain coordinates 
    // shift upward, resulting in the visual rain dropping DOWN.
    let globalY = st.y + (iTime * RAIN_SPEED * randomSpeed) + randomOffset;
    
    let localY_Loop = fract(globalY / dropSpacing);

    // 4. CRISP PIXEL SHAPING
    let horizontalShape = step(0.35, localX) * step(localX, 0.65);
    let verticalShape = step(0.0, localY_Loop) * step(localY_Loop, 0.12);
    let streak = horizontalShape * verticalShape;

    // 5. INTENSITY MASKING
    let spawnSeed = hash21(vec2<f32>(colID, 9.12));
    let intensityThreshold = 1.0 - RAIN_INTENSITY;
    let spawnDroplet = step(intensityThreshold, spawnSeed);
    let finalRain = streak * spawnDroplet;

    // 6. OUTPUT COMPOSITING
    // Convert colors to vec4 so we can define their alpha channels explicitly
    let rainColor = vec4<f32>(0.7, 0.85, 1.0, 1.0); // Opaque bright blue
    let bgColor = vec4<f32>(0.05, 0.1, 0.25, 0.4);  // Dark blue, partially transparent
    
    // mix() returns bgColor when finalRain is 0.0, and rainColor when finalRain is 1.0
    return mix(bgColor, rainColor, finalRain);
}