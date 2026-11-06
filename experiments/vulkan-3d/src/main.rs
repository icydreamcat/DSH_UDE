use std::ffi::CStr;

use ash::{vk, Entry, Instance};
use ude_scene3d::{Camera, Light, Object, RenderSettings, Scene3d};

const SHADER_TEMPLATE: &str = include_str!("shader.wgsl");


fn main() {
    let args: Vec<String> = std::env::args().collect();
    let value = |name: &str| -> Option<String> {
        args.iter().position(|arg| arg == name).and_then(|index| args.get(index + 1)).cloned()
    };
    let width = value("--width").and_then(|value| value.parse().ok()).unwrap_or(960);
    let height = value("--height").and_then(|value| value.parse().ok()).unwrap_or(540);
    let scene = match value("--scene") {
        Some(path) => {
            let text = std::fs::read_to_string(&path).expect("read scene json");
            serde_json::from_str(&text).expect("parse Scene3d json")
        }
        None => build_scene(),
    };
    let compiled = ude_scene3d::compile(&scene, width, height, 0);
    let source = build_shader(&compiled.scene);
    std::fs::write("generated.wgsl", &source).expect("write generated shader");
    let words = compile_shader(&source);
    let output = value("--out").unwrap_or_else(|| "vulkan-3d.png".to_string());
    unsafe { run(&words, width, height, &output) }.expect("vulkan render");
}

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

fn v3(value: [f32; 3]) -> String {
    format!("vec3<f32>({:.6}, {:.6}, {:.6})", value[0], value[1], value[2])
}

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

fn build_shader(scene: &Scene3d) -> String {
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
        match object.shape.as_str() {
            "plane" => {
                hit.push_str(&format!(
                    "    let h{index} = hit_plane(origin, direction, {color}, {:.4}, vec2<f32>({:.4}, {:.4}), {index}u);\n    if ({index}u != ignore && h{index}.found && (!best.found || h{index}.t < best.t)) {{ best = h{index}; }}\n",
                    object.effective_reflectivity(),
                    object.size[0].abs() * 0.5,
                    object.size[2].abs() * 0.5,
                ));
            }
            "sphere" => {
                let radius = object.size.iter().copied().fold(f32::MAX, f32::min).abs() * 0.5;
                hit.push_str(&format!(
                    "    let h{index} = hit_sphere(origin, direction, {}, {radius:.4}, {color}, {:.4}, {index}u);\n    if ({index}u != ignore && h{index}.found && (!best.found || h{index}.t < best.t)) {{ best = h{index}; }}\n",
                    v3(object.position),
                    object.effective_reflectivity(),
                ));
            }
            _ => {
                hit.push_str(&format!(
                    "    let h{index} = hit_box(origin, direction, {}, {}, {:.4}, {color}, {:.4}, {index}u);\n    if ({index}u != ignore && h{index}.found && (!best.found || h{index}.t < best.t)) {{ best = h{index}; }}\n",
                    v3(object.position),
                    v3([object.size[0].abs() * 0.5, object.size[1].abs() * 0.5, object.size[2].abs() * 0.5]),
                    object.rotation[1],
                    object.effective_reflectivity(),
                ));
            }
        }
    }
    hit.push_str("    return best;\n}\n\nfn hit_scene(origin: vec3<f32>, direction: vec3<f32>) -> Hit {\n    return hit_scene_ex(origin, direction, 0xffffffffu);\n}\n");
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

unsafe fn run(words: &[u32], width: u32, height: u32, output: &str) -> Result<(), Box<dyn std::error::Error>> {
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
    let memory_properties = instance.get_physical_device_memory_properties(physical);
    let memory_type = find_memory_type(&memory_properties, requirements.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
    let alloc_info = vk::MemoryAllocateInfo::default()
        .allocation_size(requirements.size)
        .memory_type_index(memory_type);
    let image_memory = device.allocate_memory(&alloc_info, None)?;
    device.bind_image_memory(image, image_memory, 0)?;
    let view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(vk::Format::R8G8B8A8_UNORM)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        });
    let view = device.create_image_view(&view_info, None)?;

    let binding = vk::DescriptorSetLayoutBinding::default()
        .binding(0)
        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::COMPUTE);
    let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(std::slice::from_ref(&binding));
    let descriptor_layout = device.create_descriptor_set_layout(&layout_info, None)?;
    let set_layouts = [descriptor_layout];
    let pipeline_layout_info = vk::PipelineLayoutCreateInfo::default().set_layouts(&set_layouts);
    let pipeline_layout = device.create_pipeline_layout(&pipeline_layout_info, None)?;

    let shader_info = vk::ShaderModuleCreateInfo::default().code(words);
    let shader = device.create_shader_module(&shader_info, None)?;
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

    let pool_sizes = [vk::DescriptorPoolSize {
        ty: vk::DescriptorType::STORAGE_IMAGE,
        descriptor_count: 1,
    }];
    let pool_info = vk::DescriptorPoolCreateInfo::default()
        .max_sets(1)
        .pool_sizes(&pool_sizes);
    let descriptor_pool = device.create_descriptor_pool(&pool_info, None)?;
    let allocate_info = vk::DescriptorSetAllocateInfo::default()
        .descriptor_pool(descriptor_pool)
        .set_layouts(&set_layouts);
    let descriptor_set = device.allocate_descriptor_sets(&allocate_info)?[0];
    let image_info = vk::DescriptorImageInfo::default()
        .image_view(view)
        .image_layout(vk::ImageLayout::GENERAL);
    let write = vk::WriteDescriptorSet::default()
        .dst_set(descriptor_set)
        .dst_binding(0)
        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
        .image_info(std::slice::from_ref(&image_info));
    device.update_descriptor_sets(&[write], &[]);

    let buffer_size = (width * height * 4) as u64;
    let buffer_info = vk::BufferCreateInfo::default()
        .size(buffer_size)
        .usage(vk::BufferUsageFlags::TRANSFER_DST)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let buffer = device.create_buffer(&buffer_info, None)?;
    let buffer_requirements = device.get_buffer_memory_requirements(buffer);
    let buffer_memory_type = find_memory_type(
        &memory_properties,
        buffer_requirements.memory_type_bits,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    )?;
    let buffer_alloc = vk::MemoryAllocateInfo::default()
        .allocation_size(buffer_requirements.size)
        .memory_type_index(buffer_memory_type);
    let buffer_memory = device.allocate_memory(&buffer_alloc, None)?;
    device.bind_buffer_memory(buffer, buffer_memory, 0)?;

    let command_pool_info = vk::CommandPoolCreateInfo::default().queue_family_index(queue_family);
    let command_pool = device.create_command_pool(&command_pool_info, None)?;
    let command_alloc = vk::CommandBufferAllocateInfo::default()
        .command_pool(command_pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(1);
    let command_buffer = device.allocate_command_buffers(&command_alloc)?[0];

    let render_start = std::time::Instant::now();
    let begin = vk::CommandBufferBeginInfo::default();
    device.begin_command_buffer(command_buffer, &begin)?;
    let to_general = vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::UNDEFINED)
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
    eprintln!("compute+readback: {:.2} ms", render_start.elapsed().as_secs_f64() * 1000.0);

    let ptr = device.map_memory(buffer_memory, 0, buffer_size, vk::MemoryMapFlags::empty())? as *const u8;
    let rgba = std::slice::from_raw_parts(ptr, buffer_size as usize).to_vec();
    device.unmap_memory(buffer_memory);
    image::save_buffer(output, &rgba, width, height, image::ColorType::Rgba8)?;

    device.destroy_buffer(buffer, None);
    device.free_memory(buffer_memory, None);
    device.destroy_command_pool(command_pool, None);
    device.destroy_descriptor_pool(descriptor_pool, None);
    device.destroy_pipeline(pipeline, None);
    device.destroy_pipeline_layout(pipeline_layout, None);
    device.destroy_shader_module(shader, None);
    device.destroy_descriptor_set_layout(descriptor_layout, None);
    device.destroy_image_view(view, None);
    device.destroy_image(image, None);
    device.free_memory(image_memory, None);
    device.destroy_device(None);
    instance.destroy_instance(None);
    Ok(())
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
