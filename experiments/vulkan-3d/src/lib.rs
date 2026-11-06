use std::ffi::CStr;
use std::sync::Arc;

use rayon::prelude::*;

use ash::{vk, Entry, Instance};
use ude_scene3d::{Camera, Light, Object, RenderSettings, Scene3d, MaterialAtlasBake, atlas_tile_for_quality, bake_scene_atlas};

const SHADER_TEMPLATE: &str = include_str!("shader.wgsl");


fn build_scene() -> Scene3d {
    Scene3d {
        camera: Camera {
            position: [3.2, 2.0, 4.6],
            target: [0.0, 0.45, 0.0],
            up: [0.0, 1.0, 0.0],
            fov: 42.0,
            near: 0.1,
            far: 100.0,
            keyframes: Vec::new(),
        },
        environment: Default::default(),
        light: Light {
            direction: [-0.35, -1.0, -0.4],
            color: "#FFFFFF".into(),
            intensity: 1.0,
            ambient: 0.2,
            radius: 0.3,
            shadow_samples: 8,
        },
        objects: vec![
            Object {
                shape: "plane".into(),
                position: [0.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0],
                size: [5.2, 0.0, 5.2],
                color: "#233C36".into(),
                reflectivity: 0.3,
                emissive: 0.0,
                material: None,
                material_graph: None,
            },
            Object {
                shape: "box".into(),
                position: [0.0, 0.7, 0.0],
                rotation: [0.0, 28.0, 0.0],
                size: [1.35, 1.4, 1.35],
                color: "#D4AF37".into(),
                reflectivity: 0.18,
                emissive: 0.0,
                material: None,
                material_graph: None,
            },
            Object {
                shape: "box".into(),
                position: [1.35, 0.32, 0.3],
                rotation: [0.0, -18.0, 0.0],
                size: [0.6, 0.64, 0.6],
                color: "#C83232".into(),
                reflectivity: 0.12,
                emissive: 0.0,
                material: None,
                material_graph: None,
            },
        ],
        background: "#0B0D12".into(),
        render: RenderSettings {
            mode: "pathtrace".into(),
            samples: 8,
            bounces: 1,
            scope: "full".into(),
            selected_objects: Vec::new(),
            context: "still".into(),
            quality: "preview".into(),
            allow_global_pathtrace: false,
        },
    }
}

fn linear(hex: &str) -> [f32; 3] {
    let raw = hex.trim().trim_start_matches('#');
    let channel = |range: std::ops::Range<usize>| {
        let value = u8::from_str_radix(raw.get(range).unwrap_or("ff"), 16).unwrap_or(255) as f32 / 255.0;
        if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    };
    [channel(0..2), channel(2..4), channel(4..6)]
}

fn background_alpha(hex: &str) -> f32 {
    let raw = hex.trim().trim_start_matches('#');
    if raw.len() >= 8 {
        u8::from_str_radix(&raw[6..8], 16).unwrap_or(255) as f32 / 255.0
    } else {
        1.0
    }
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

fn v3(value: [f32; 3]) -> String {
    format!("vec3<f32>({:.6}, {:.6}, {:.6})", value[0], value[1], value[2])
}

const ATLAS_MAX: u32 = 2048;

fn sample_grid(scene: &Scene3d) -> u32 {
    match scene.render.quality.as_str() {
        "draft" => 4,
        "hero" => 16,
        "final" => 24,
        _ => 8,
    }
}

fn bounce_count(scene: &Scene3d) -> u32 {
    match scene.render.quality.as_str() {
        "draft" => 2,
        "hero" => 6,
        "final" => 8,
        _ => 4,
    }
}

fn build_shader(scene: &Scene3d, atlas: &MaterialAtlasBake) -> String {
    let camera = scene.camera.position;
    let target = scene.camera.target;
    let forward = [
        target[0] - camera[0],
        target[1] - camera[1],
        target[2] - camera[2],
    ];
    let forward_len = (forward[0] * forward[0] + forward[1] * forward[1] + forward[2] * forward[2]).sqrt();
    let forward = [forward[0] / forward_len, forward[1] / forward_len, forward[2] / forward_len];
    let light = [
        -scene.light.direction[0],
        -scene.light.direction[1],
        -scene.light.direction[2],
    ];
    let light_len = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
    let light = [light[0] / light_len, light[1] / light_len, light[2] / light_len];
    let mut hit = String::from("fn hit_scene_ex(origin: vec3<f32>, direction: vec3<f32>, ignore: u32) -> Hit {\n    var best = miss();\n");
    for (index, object) in scene.objects.iter().enumerate() {
        let color = linear(object.effective_color());
        let color = v3(color);
        let (atlas_rect, metalness) = atlas
            .objects
            .get(index)
            .and_then(|entry| entry.as_ref())
            .map(|entry| (entry.rect, entry.metalness))
            .unwrap_or(([0.0, 0.0, 0.0, 0.0], object.effective_reflectivity()));
        let atlas = format!(
            "vec4<f32>({:.6}, {:.6}, {:.6}, {:.6})",
            atlas_rect[0], atlas_rect[1], atlas_rect[2], atlas_rect[3]
        );
        match object.shape.as_str() {
            "plane" => {
                hit.push_str(&format!(
                    "    let h{index} = hit_plane(origin, direction, {color}, {:.4}, vec2<f32>({:.4}, {:.4}), {index}u, {atlas}, {metalness:.4});\n    if ({index}u != ignore && h{index}.found && (!best.found || h{index}.t < best.t)) {{ best = h{index}; }}\n",
                    object.effective_reflectivity(),
                    object.size[0].abs() * 0.5,
                    object.size[2].abs() * 0.5,
                ));
            }
            "sphere" => {
                let radius = object.size.iter().copied().fold(f32::MAX, f32::min).abs() * 0.5;
                hit.push_str(&format!(
                    "    let h{index} = hit_sphere(origin, direction, {}, {radius:.4}, {color}, {:.4}, {index}u, {atlas}, {metalness:.4});\n    if ({index}u != ignore && h{index}.found && (!best.found || h{index}.t < best.t)) {{ best = h{index}; }}\n",
                    v3(object.position),
                    object.effective_reflectivity(),
                ));
            }
            _ => {
                hit.push_str(&format!(
                    "    let h{index} = hit_box(origin, direction, {}, {}, {:.4}, {color}, {:.4}, {index}u, {atlas}, {metalness:.4});\n    if ({index}u != ignore && h{index}.found && (!best.found || h{index}.t < best.t)) {{ best = h{index}; }}\n",
                    v3(object.position),
                    v3([object.size[0].abs() * 0.5, object.size[1].abs() * 0.5, object.size[2].abs() * 0.5]),
                    object.rotation[1],
                    object.effective_reflectivity(),
                ));
            }
        }
    }
    hit.push_str("    return best;\n}\n\nfn hit_scene(origin: vec3<f32>, direction: vec3<f32>) -> Hit {\n    return hit_scene_ex(origin, direction, 0xffffffffu);\n}\n");
    let mut contact = String::from("fn contact_shadow(p: vec3<f32>) -> f32 {\n    var occ = 0.0;\n");
    for object in &scene.objects {
        match object.shape.as_str() {
            "plane" => {}
            "sphere" => {
                let radius = object.size.iter().copied().fold(f32::MAX, f32::min).abs() * 0.5;
                contact.push_str(&format!(
                    "    occ = max(occ, 1.0 - smoothstep(0.0, {:.4}, max(length(p.xz - vec2<f32>({:.4}, {:.4})) - {:.4}, 0.0)));\n",
                    radius + 0.45,
                    object.position[0],
                    object.position[2],
                    radius,
                ));
            }
            _ => {
                let hx = object.size[0].abs() * 0.5;
                let hz = object.size[2].abs() * 0.5;
                contact.push_str(&format!(
                    "    {{ let d = vec2<f32>(max(abs(p.x - {:.4}) - {:.4}, 0.0), max(abs(p.z - {:.4}) - {:.4}, 0.0)); occ = max(occ, 1.0 - smoothstep(0.0, {:.4}, length(d))); }}\n",
                    object.position[0],
                    hx,
                    object.position[2],
                    hz,
                    hx.max(hz) + 0.45,
                ));
            }
        }
    }
    contact.push_str("    return occ;\n}\n");
    hit.push_str(&contact);
    let background = linear(&scene.background);
    SHADER_TEMPLATE
        .replace("// __HIT_SCENE__", &hit)
        .replace("__LIGHT__", &v3(light))
        .replace("__LIGHT_INTENSITY__", &format!("{:.4}", scene.light.intensity))
        .replace("__AMBIENT__", &format!("{:.4}", scene.light.ambient))
        .replace("__SHADOW_SAMPLES__", &scene.light.shadow_samples.max(1).to_string())
        .replace("__SHADOW_RADIUS__", &format!("{:.4}", scene.light.radius))
        .replace("__CAMERA_ORIGIN__", &v3(camera))
        .replace("__CAMERA_LOOK__", &v3(target))
        .replace("__TAN_HALF__", &format!("{:.6}", (scene.camera.fov.to_radians() * 0.5).tan()))
        .replace("__BACKGROUND__", &v3(background))
        .replace("__ENV_SKY__", &v3(linear(&scene.environment.sky)))
        .replace("__ENV_HORIZON__", &v3(linear(&scene.environment.horizon)))
        .replace("__ENV_GROUND__", &v3(linear(&scene.environment.ground)))
        .replace("__ENV_INTENSITY__", &format!("{:.4}", scene.environment.intensity))
        .replace("__BACKGROUND_ALPHA__", &format!("{:.4}", background_alpha(&scene.background)))
        .replace("__ATLAS_SIZE__", &format!("{:.1}", atlas.size as f32))
        .replace("__ATLAS_SIZE_U__", &format!("{}u", atlas.size))
        .replace("__ATLAS_MAX_INDEX__", &format!("{}", atlas.size - 1))
        .replace("__SAMPLE_GRID__", &format!("{}", sample_grid(scene)))
        .replace("__BOUNCES__", &format!("{}", bounce_count(scene)))
}

fn compile_shader(source: &str) -> Vec<u32> {
    let module = naga::front::wgsl::parse_str(source).expect("wgsl parse");
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    let info = validator.validate(&module).expect("wgsl validate");
    let options = naga::back::spv::Options::default();
    let pipeline = naga::back::spv::PipelineOptions {
        shader_stage: naga::ShaderStage::Compute,
        entry_point: "main".to_string(),
    };
    naga::back::spv::write_vec(&module, &info, &options, Some(&pipeline)).expect("spv")
}

struct Frame {
    width: u32,
    height: u32,
    image: vk::Image,
    image_memory: vk::DeviceMemory,
    view: vk::ImageView,
    buffer: vk::Buffer,
    buffer_memory: vk::DeviceMemory,
    descriptor_pool: vk::DescriptorPool,
    descriptor_set: vk::DescriptorSet,
    command_pool: vk::CommandPool,
    command_buffer: vk::CommandBuffer,
    image_layout: vk::ImageLayout,
    albedo_buffer: vk::Buffer,
    albedo_memory: vk::DeviceMemory,
    data_buffer: vk::Buffer,
    data_memory: vk::DeviceMemory,
    extra_buffer: vk::Buffer,
    extra_memory: vk::DeviceMemory,
    atlas_hash: u64,
}

pub struct VulkanContext {
    entry: Entry,
    instance: Instance,
    device: ash::Device,
    physical: vk::PhysicalDevice,
    queue: vk::Queue,
    queue_family: u32,
    memory_properties: vk::PhysicalDeviceMemoryProperties,
    cache: Option<(u64, vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline, vk::ShaderModule)>,
    frame: Option<Frame>,
}

pub unsafe fn create_context() -> Result<VulkanContext, Box<dyn std::error::Error>> {
    let entry = Entry::load()?;
    let app_info = vk::ApplicationInfo::default()
        .application_name(CStr::from_bytes_with_nul(b"ude-vulkan-3d\0")?)
        .api_version(vk::make_api_version(0, 1, 3, 0));
    let instance_info = vk::InstanceCreateInfo::default().application_info(&app_info);
    let instance: Instance = entry.create_instance(&instance_info, None)?;

    let devices = instance.enumerate_physical_devices()?;
    let physical = devices
        .into_iter()
        .find(|device| {
            let properties = instance.get_physical_device_properties(*device);
            properties.device_type == vk::PhysicalDeviceType::DISCRETE_GPU
        })
        .ok_or("no discrete Vulkan GPU")?;
    let properties = instance.get_physical_device_properties(physical);
    let name = CStr::from_ptr(properties.device_name.as_ptr()).to_string_lossy();
    let extensions = instance.enumerate_device_extension_properties(physical)?;
    let has_ray_query = extensions
        .iter()
        .any(|ext| CStr::from_ptr(ext.extension_name.as_ptr()).to_string_lossy() == "VK_KHR_ray_query");
    let has_ray_pipeline = extensions
        .iter()
        .any(|ext| CStr::from_ptr(ext.extension_name.as_ptr()).to_string_lossy() == "VK_KHR_ray_tracing_pipeline");
    eprintln!("device: {name}");
    eprintln!("ray_query: {has_ray_query} / ray_pipeline: {has_ray_pipeline}");

    let queue_families = instance.get_physical_device_queue_family_properties(physical);
    let queue_family = queue_families
        .iter()
        .position(|family| family.queue_flags.contains(vk::QueueFlags::COMPUTE))
        .ok_or("no compute queue")? as u32;
    let priority = [1.0f32];
    let queue_info = vk::DeviceQueueCreateInfo::default()
        .queue_family_index(queue_family)
        .queue_priorities(&priority);
    let device_info = vk::DeviceCreateInfo::default().queue_create_infos(std::slice::from_ref(&queue_info));
    let device = instance.create_device(physical, &device_info, None)?;
    let queue = device.get_device_queue(queue_family, 0);
    let memory_properties = instance.get_physical_device_memory_properties(physical);
    Ok(VulkanContext {
        entry, instance, device, physical, queue, queue_family, memory_properties,
        cache: None,
        frame: None,
    })
}

unsafe fn create_pipeline(
    context: &mut VulkanContext,
    words: &[u32],
    hash: u64,
) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), Box<dyn std::error::Error>> {
    let device = context.device.clone();
    let mut bindings = vec![
        vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::COMPUTE),
    ];
    for binding_index in 1..=3 {
        bindings.push(
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding_index)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        );
    }
    let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
    let descriptor_layout = device.create_descriptor_set_layout(&layout_info, None)?;
    let set_layouts = [descriptor_layout];
    let pipeline_layout = device.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&set_layouts), None)?;
    let shader = device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(words), None)?;
    let entry_name = CStr::from_bytes_with_nul(b"main\0")?;
    let stage = vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::COMPUTE)
        .module(shader)
        .name(entry_name);
    let compute_info = vk::ComputePipelineCreateInfo::default()
        .stage(stage)
        .layout(pipeline_layout);
    let pipeline = device.create_compute_pipelines(vk::PipelineCache::null(), std::slice::from_ref(&compute_info), None)
        .map_err(|(_, err)| err)?[0];
    if let Some((_, old_descriptor, old_layout, old_pipeline, old_shader)) = context.cache.take() {
        device.destroy_pipeline(old_pipeline, None);
        device.destroy_pipeline_layout(old_layout, None);
        device.destroy_descriptor_set_layout(old_descriptor, None);
        device.destroy_shader_module(old_shader, None);
    }
    context.cache = Some((hash, descriptor_layout, pipeline_layout, pipeline, shader));
    Ok((descriptor_layout, pipeline_layout, pipeline))
}

unsafe fn create_frame(
    device: &ash::Device,
    memory_properties: vk::PhysicalDeviceMemoryProperties,
    descriptor_layout: vk::DescriptorSetLayout,
    width: u32,
    height: u32,
) -> Result<Frame, Box<dyn std::error::Error>> {
    let image_info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(vk::Format::R8G8B8A8_UNORM)
        .extent(vk::Extent3D { width, height, depth: 1 })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    let image = device.create_image(&image_info, None)?;
    let requirements = device.get_image_memory_requirements(image);
    let memory_type = find_memory_type(&memory_properties, requirements.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
    let image_memory = device.allocate_memory(&vk::MemoryAllocateInfo::default()
        .allocation_size(requirements.size)
        .memory_type_index(memory_type), None)?;
    device.bind_image_memory(image, image_memory, 0)?;
    let view = device.create_image_view(&vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(vk::Format::R8G8B8A8_UNORM)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        }), None)?;
    let pool_sizes = [
        vk::DescriptorPoolSize { ty: vk::DescriptorType::STORAGE_IMAGE, descriptor_count: 1 },
        vk::DescriptorPoolSize { ty: vk::DescriptorType::STORAGE_BUFFER, descriptor_count: 3 },
    ];
    let descriptor_pool = device.create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(1).pool_sizes(&pool_sizes), None)?;
    let set_layouts = [descriptor_layout];
    let descriptor_set = device.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default()
        .descriptor_pool(descriptor_pool)
        .set_layouts(&set_layouts))?[0];
    let descriptor_image = vk::DescriptorImageInfo::default()
        .image_view(view)
        .image_layout(vk::ImageLayout::GENERAL);
    device.update_descriptor_sets(&[vk::WriteDescriptorSet::default()
        .dst_set(descriptor_set)
        .dst_binding(0)
        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
        .image_info(std::slice::from_ref(&descriptor_image))], &[]);
    let atlas_bytes = (ATLAS_MAX * ATLAS_MAX * 4 * 4) as u64;
    let albedo_buffer = device.create_buffer(&vk::BufferCreateInfo::default()
        .size(atlas_bytes)
        .usage(vk::BufferUsageFlags::STORAGE_BUFFER)
        .sharing_mode(vk::SharingMode::EXCLUSIVE), None)?;
    let albedo_requirements = device.get_buffer_memory_requirements(albedo_buffer);
    let albedo_memory_type = find_memory_type(&memory_properties, albedo_requirements.memory_type_bits, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)?;
    let albedo_memory = device.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(albedo_requirements.size).memory_type_index(albedo_memory_type), None)?;
    device.bind_buffer_memory(albedo_buffer, albedo_memory, 0)?;
    let data_buffer = device.create_buffer(&vk::BufferCreateInfo::default()
        .size(atlas_bytes)
        .usage(vk::BufferUsageFlags::STORAGE_BUFFER)
        .sharing_mode(vk::SharingMode::EXCLUSIVE), None)?;
    let data_requirements = device.get_buffer_memory_requirements(data_buffer);
    let data_memory_type = find_memory_type(&memory_properties, data_requirements.memory_type_bits, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)?;
    let data_memory = device.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(data_requirements.size).memory_type_index(data_memory_type), None)?;
    device.bind_buffer_memory(data_buffer, data_memory, 0)?;
    let extra_buffer = device.create_buffer(&vk::BufferCreateInfo::default()
        .size(atlas_bytes)
        .usage(vk::BufferUsageFlags::STORAGE_BUFFER)
        .sharing_mode(vk::SharingMode::EXCLUSIVE), None)?;
    let extra_requirements = device.get_buffer_memory_requirements(extra_buffer);
    let extra_memory_type = find_memory_type(&memory_properties, extra_requirements.memory_type_bits, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)?;
    let extra_memory = device.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(extra_requirements.size).memory_type_index(extra_memory_type), None)?;
    device.bind_buffer_memory(extra_buffer, extra_memory, 0)?;
    let albedo_info = vk::DescriptorBufferInfo::default().buffer(albedo_buffer).offset(0).range(atlas_bytes);
    let data_info = vk::DescriptorBufferInfo::default().buffer(data_buffer).offset(0).range(atlas_bytes);
    let extra_info = vk::DescriptorBufferInfo::default().buffer(extra_buffer).offset(0).range(atlas_bytes);
    device.update_descriptor_sets(&[
        vk::WriteDescriptorSet::default().dst_set(descriptor_set).dst_binding(1).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(std::slice::from_ref(&albedo_info)),
        vk::WriteDescriptorSet::default().dst_set(descriptor_set).dst_binding(2).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(std::slice::from_ref(&data_info)),
        vk::WriteDescriptorSet::default().dst_set(descriptor_set).dst_binding(3).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(std::slice::from_ref(&extra_info)),
    ], &[]);
    let buffer_size = (width * height * 4) as u64;
    let buffer = device.create_buffer(&vk::BufferCreateInfo::default()
        .size(buffer_size)
        .usage(vk::BufferUsageFlags::TRANSFER_DST)
        .sharing_mode(vk::SharingMode::EXCLUSIVE), None)?;
    let buffer_requirements = device.get_buffer_memory_requirements(buffer);
    let buffer_memory_type = find_memory_type(&memory_properties, buffer_requirements.memory_type_bits, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)?;
    let buffer_memory = device.allocate_memory(&vk::MemoryAllocateInfo::default()
        .allocation_size(buffer_requirements.size)
        .memory_type_index(buffer_memory_type), None)?;
    device.bind_buffer_memory(buffer, buffer_memory, 0)?;
    let command_pool = device.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(0), None)?;
    let command_buffer = device.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default()
        .command_pool(command_pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(1))?[0];
    Ok(Frame {
        width,
        height,
        image,
        image_memory,
        view,
        buffer,
        buffer_memory,
        descriptor_pool,
        descriptor_set,
        command_pool,
        command_buffer,
        image_layout: vk::ImageLayout::UNDEFINED,
        albedo_buffer,
        albedo_memory,
        data_buffer,
        data_memory,
        extra_buffer,
        extra_memory,
        atlas_hash: 0,
    })
}

pub unsafe fn render_with_context(
    context: &mut VulkanContext,
    words: &[u32],
    width: u32,
    height: u32,
    atlas: &MaterialAtlasBake,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let device = context.device.clone();
    let physical = context.physical;
    let queue = context.queue;
    let queue_family = context.queue_family;
    let memory_properties = context.memory_properties;
    let hash = words.iter().fold(1469598103934665603u64, |hash, word| {
        (hash ^ u64::from(*word)).wrapping_mul(1099511628211)
    });
    let cached = context.cache.as_ref().and_then(|entry| {
        if entry.0 == hash {
            Some((entry.1, entry.2, entry.3))
        } else {
            None
        }
    });
    let (descriptor_layout, pipeline_layout, pipeline) = match cached {
        Some(value) => value,
        None => create_pipeline(context, words, hash)?,
    };
    let needs_frame = context
        .frame
        .as_ref()
        .map(|frame| frame.width != width || frame.height != height)
        .unwrap_or(true);
    if needs_frame {
        context.frame = Some(create_frame(&device, memory_properties, descriptor_layout, width, height)?);
    }
    let frame = context.frame.as_ref().expect("frame");
    let image = frame.image;
    let view = frame.view;
    let buffer = frame.buffer;
    let buffer_memory = frame.buffer_memory;
    let descriptor_set = frame.descriptor_set;
    let command_buffer = frame.command_buffer;
    let image_layout = frame.image_layout;
    let buffer_size = (width * height * 4) as u64;
    let atlas_bytes = (atlas.size * atlas.size * 4) as usize;
    if context.frame.as_ref().map(|frame| frame.atlas_hash) != Some(atlas.hash) {
        let ptr = device.map_memory(frame.albedo_memory, 0, ((atlas.size * atlas.size * 4) * 4) as u64, vk::MemoryMapFlags::empty())? as *mut f32;
        std::ptr::copy_nonoverlapping(atlas.albedo.as_ptr(), ptr, atlas_bytes);
        device.unmap_memory(frame.albedo_memory);
        let ptr = device.map_memory(frame.data_memory, 0, ((atlas.size * atlas.size * 4) * 4) as u64, vk::MemoryMapFlags::empty())? as *mut f32;
        std::ptr::copy_nonoverlapping(atlas.data.as_ptr(), ptr, atlas_bytes);
        device.unmap_memory(frame.data_memory);
        let ptr = device.map_memory(frame.extra_memory, 0, ((atlas.size * atlas.size * 4) * 4) as u64, vk::MemoryMapFlags::empty())? as *mut f32;
        std::ptr::copy_nonoverlapping(atlas.extra.as_ptr(), ptr, atlas_bytes);
        device.unmap_memory(frame.extra_memory);
        if let Some(frame) = context.frame.as_mut() {
            frame.atlas_hash = atlas.hash;
        }
    }

    let render_start = std::time::Instant::now();
    device.reset_command_buffer(command_buffer, vk::CommandBufferResetFlags::empty())?;
    let begin = vk::CommandBufferBeginInfo::default();
    device.begin_command_buffer(command_buffer, &begin)?;
    let to_general = vk::ImageMemoryBarrier::default()
        .old_layout(image_layout)
        .new_layout(vk::ImageLayout::GENERAL)
        .image(image)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        })
        .src_access_mask(vk::AccessFlags::empty())
        .dst_access_mask(vk::AccessFlags::SHADER_WRITE);
    device.cmd_pipeline_barrier(
        command_buffer,
        vk::PipelineStageFlags::TOP_OF_PIPE,
        vk::PipelineStageFlags::COMPUTE_SHADER,
        vk::DependencyFlags::empty(),
        &[],
        &[],
        &[to_general],
    );
    device.cmd_bind_pipeline(command_buffer, vk::PipelineBindPoint::COMPUTE, pipeline);
    device.cmd_bind_descriptor_sets(
        command_buffer,
        vk::PipelineBindPoint::COMPUTE,
        pipeline_layout,
        0,
        &[descriptor_set],
        &[],
    );
    device.cmd_dispatch(command_buffer, width.div_ceil(8), height.div_ceil(8), 1);
    let to_transfer = vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::GENERAL)
        .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
        .image(image)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        })
        .src_access_mask(vk::AccessFlags::SHADER_WRITE)
        .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
    device.cmd_pipeline_barrier(
        command_buffer,
        vk::PipelineStageFlags::COMPUTE_SHADER,
        vk::PipelineStageFlags::TRANSFER,
        vk::DependencyFlags::empty(),
        &[],
        &[],
        &[to_transfer],
    );
    let region = vk::BufferImageCopy::default()
        .image_subresource(vk::ImageSubresourceLayers {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            mip_level: 0,
            base_array_layer: 0,
            layer_count: 1,
        })
        .image_extent(vk::Extent3D { width, height, depth: 1 });
    device.cmd_copy_image_to_buffer(
        command_buffer,
        image,
        vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
        buffer,
        &[region],
    );
    device.end_command_buffer(command_buffer)?;

    let submit = vk::SubmitInfo::default().command_buffers(std::slice::from_ref(&command_buffer));
    device.queue_submit(queue, &[submit], vk::Fence::null())?;
    device.device_wait_idle()?;
    if let Some(frame) = context.frame.as_mut() {
        frame.image_layout = vk::ImageLayout::TRANSFER_SRC_OPTIMAL;
    }
    eprintln!("compute+readback: {:.2} ms", render_start.elapsed().as_secs_f64() * 1000.0);

    let ptr = device.map_memory(buffer_memory, 0, buffer_size, vk::MemoryMapFlags::empty())? as *const u8;
    let rgba = std::slice::from_raw_parts(ptr, buffer_size as usize).to_vec();
    device.unmap_memory(buffer_memory);
    // caller owns the RGBA frame

    Ok(rgba)
}

impl Drop for VulkanContext {
    fn drop(&mut self) {
        unsafe {
            if let Some(frame) = self.frame.take() {
                self.device.destroy_buffer(frame.buffer, None);
                self.device.free_memory(frame.buffer_memory, None);
                self.device.destroy_buffer(frame.albedo_buffer, None);
                self.device.free_memory(frame.albedo_memory, None);
                self.device.destroy_buffer(frame.data_buffer, None);
                self.device.free_memory(frame.data_memory, None);
                self.device.destroy_buffer(frame.extra_buffer, None);
                self.device.free_memory(frame.extra_memory, None);
                self.device.destroy_command_pool(frame.command_pool, None);
                self.device.destroy_descriptor_pool(frame.descriptor_pool, None);
                self.device.destroy_image_view(frame.view, None);
                self.device.destroy_image(frame.image, None);
                self.device.free_memory(frame.image_memory, None);
            }
            if let Some((_, descriptor, layout, pipeline, shader)) = self.cache.take() {
                self.device.destroy_pipeline(pipeline, None);
                self.device.destroy_pipeline_layout(layout, None);
                self.device.destroy_descriptor_set_layout(descriptor, None);
                self.device.destroy_shader_module(shader, None);
            }
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

fn find_memory_type(
    properties: &vk::PhysicalDeviceMemoryProperties,
    bits: u32,
    flags: vk::MemoryPropertyFlags,
) -> Result<u32, Box<dyn std::error::Error>> {
    for index in 0..properties.memory_type_count {
        if bits & (1 << index) != 0 && properties.memory_types[index as usize].property_flags.contains(flags) {
            return Ok(index);
        }
    }
    Err("no suitable memory type".into())
}

pub fn denoise_rgba(rgba: &[u8], width: u32, height: u32, passes: u32) -> Vec<u8> {
    if rgba.len() < (width * height * 4) as usize { return rgba.to_vec(); }
    let mut current = rgba.to_vec();
    let mut out = vec![0u8; rgba.len()];
    let spatial = [1.0f32, 2.0, 1.0, 2.0, 4.0, 2.0, 1.0, 2.0, 1.0];
    let threshold = 0.24f32 * 0.24f32;
    let row_bytes = (width * 4) as usize;
    for _ in 0..passes {
        out.par_chunks_mut(row_bytes)
            .enumerate()
            .for_each(|(y, row)| {
                let y = y as i32;
                for x in 0..width as i32 {
                    let index = (x as usize) * 4;
                    let center = [
                        current[(y as u32 * width + x as u32) as usize * 4] as f32 / 255.0,
                        current[(y as u32 * width + x as u32) as usize * 4 + 1] as f32 / 255.0,
                        current[(y as u32 * width + x as u32) as usize * 4 + 2] as f32 / 255.0,
                    ];
                    let mut sum = [0.0f32; 3];
                    let mut weight = 0.0f32;
                    for dy in -1i32..=1 {
                        let sy = (y + dy).clamp(0, height as i32 - 1) as u32;
                        for dx in -1i32..=1 {
                            let sx = (x + dx).clamp(0, width as i32 - 1) as u32;
                            let sample = ((sy * width + sx) * 4) as usize;
                            let color = [
                                current[sample] as f32 / 255.0,
                                current[sample + 1] as f32 / 255.0,
                                current[sample + 2] as f32 / 255.0,
                            ];
                            let distance = (color[0] - center[0]).powi(2)
                                + (color[1] - center[1]).powi(2)
                                + (color[2] - center[2]).powi(2);
                            if distance > threshold { continue; }
                            let w = spatial[((dy + 1) * 3 + (dx + 1)) as usize];
                            sum[0] += color[0] * w;
                            sum[1] += color[1] * w;
                            sum[2] += color[2] * w;
                            weight += w;
                        }
                    }
                    let inv = 1.0 / weight.max(1e-6);
                    row[index] = (sum[0] * inv * 255.0).clamp(0.0, 255.0) as u8;
                    row[index + 1] = (sum[1] * inv * 255.0).clamp(0.0, 255.0) as u8;
                    row[index + 2] = (sum[2] * inv * 255.0).clamp(0.0, 255.0) as u8;
                    row[index + 3] = current[(y as u32 * width + x as u32) as usize * 4 + 3];
                }
            });
        std::mem::swap(&mut current, &mut out);
    }
    current
}

#[repr(C)]
pub struct UdeVkImage {
    pub data: *mut u8,
    pub len: usize,
    pub width: u32,
    pub height: u32,
}

pub struct VulkanHandle {
    context: VulkanContext,
    width: u32,
    height: u32,
    denoise_passes: u32,
    cached: Option<(u64, Vec<u32>)>,
    cached_atlas: Option<(u64, Arc<MaterialAtlasBake>)>,
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ude_vk_create(width: u32, height: u32) -> *mut VulkanHandle {
    match create_context() {
        Ok(context) => Box::into_raw(Box::new(VulkanHandle { context, width, height, denoise_passes: 4, cached: None, cached_atlas: None })),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Render a Scene3d JSON with an existing Vulkan context and return raw RGBA.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ude_vk_render_scene(
    handle: *mut VulkanHandle,
    json: *const u8,
    json_len: usize,
    out: *mut UdeVkImage,
) -> i32 {
    if handle.is_null() || json.is_null() || out.is_null() {
        return 1;
    }
    let handle = &mut *handle;
    let bytes = std::slice::from_raw_parts(json, json_len);
    let Ok(text) = std::str::from_utf8(bytes) else { return 2; };
    let Ok(mut scene) = serde_json::from_str::<Scene3d>(text) else { return 3; };
    // The caller has already evaluated camera keyframes; compile must not
    // snap the camera back to frame 0.
    scene.camera.keyframes.clear();
    handle.denoise_passes = match scene.render.quality.as_str() {
        "draft" => 2,
        "preview" => 3,
        "hero" => 2,
        "final" => 4,
        _ => 3,
    };
    let compiled = ude_scene3d::compile(&scene, handle.width, handle.height, 0);
    let base_dir = std::env::current_dir().unwrap_or_default();
    let atlas_hash = bytes.iter().fold(1469598103934665603u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(1099511628211)
    });
    let atlas = match handle.cached_atlas.as_ref() {
        Some((cached, atlas)) if *cached == atlas_hash => Arc::clone(atlas),
        _ => {
            let tile = atlas_tile_for_quality(&compiled.scene.render.quality);
            let atlas = Arc::new(bake_scene_atlas(&compiled.scene, tile, &base_dir)
                .expect("material atlas bake"));
            handle.cached_atlas = Some((atlas_hash, Arc::clone(&atlas)));
            atlas
        }
    };
    let source = build_shader(&compiled.scene, &atlas);
    let hash = source.bytes().fold(1469598103934665603u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(1099511628211)
    });
    let words = match handle.cached.as_ref() {
        Some((cached, words)) if *cached == hash => words.clone(),
        _ => {
            let words = compile_shader(&source);
            handle.cached = Some((hash, words.clone()));
            words
        }
    };
    let Ok(rgba) = render_with_context(&mut handle.context, &words, handle.width, handle.height, &atlas) else {
        return 4;
    };
    let rgba = denoise_rgba(&rgba, handle.width, handle.height, handle.denoise_passes);
    let mut boxed = rgba.into_boxed_slice();
    let data = boxed.as_mut_ptr();
    let len = boxed.len();
    std::mem::forget(boxed);
    *out = UdeVkImage {
        data,
        len,
        width: handle.width,
        height: handle.height,
    };
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ude_vk_destroy(handle: *mut VulkanHandle) {
    if handle.is_null() {
        return;
    }
    let handle = Box::from_raw(handle);
    let _ = handle;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ude_vk_free_image(image: *mut UdeVkImage) {
    if image.is_null() { return; }
    let image = &mut *image;
    if !image.data.is_null() {
        let _ = Vec::from_raw_parts(image.data, image.len, image.len);
        image.data = std::ptr::null_mut();
        image.len = 0;
    }
}
