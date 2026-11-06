import z from '@deepseek-ai/schemastery'

/**
 * UDE settings are profile defaults. They are volatile so the Settings form can
 * edit them in place; engine consumers read them when a new job/session starts.
 */
export const Config = z.object({
  workspace: z.string().default('').description('UDE workspace path; blank uses UDE_WORKSPACE').volatile(),
  output: z.string().default('').description('Output path override').volatile(),
  cache: z.string().default('').description('Cache path override').volatile(),
  ffmpeg: z.string().default('').description('FFmpeg executable path').volatile(),
  vulkanDll: z.string().default('').description('Vulkan backend DLL path').volatile(),
  designMode: z.string().default('rules').description('Default orchestration mode').volatile(),
  planLock: z.boolean().default(true).description('Require an accepted manifest before live-document writes').volatile(),
  cpuCores: z.number().min(1).max(64).default(8).description('CPU worker pool size').volatile(),
  gpuMode: z.string().default('auto').description('auto, discrete or integrated').volatile(),
  rtMode: z.string().default('off').description('off, engine or vulkan').volatile(),
  rtIntensity: z.number().min(0).max(1).default(0.5).description('Ray-traced / raster blend ratio').volatile(),
  spp: z.number().min(1).max(4096).default(16).description('Samples per pixel').volatile(),
  canvasPreset: z.string().default('1080p').description('1080p or 4k canvas preset').volatile(),
  recordingSource: z.string().default('window').description('Default recording source').volatile(),
  recordingAudio: z.string().default('none').description('Default audio source').volatile(),
  recordingCodec: z.string().default('h264').description('Default recording codec').volatile(),
  recordingBitrate: z.number().min(100).max(100000).default(12000).description('Default bitrate in kbps').volatile(),
  recordingOutput: z.string().default('output/recordings').description('Default recording folder').volatile(),
  aiAllowed: z.boolean().default(false).description('Allow AI tools to start recording').volatile(),
  assetRoots: z.array(z.string()).default([]).description('Additional asset roots').volatile(),
  imageProvider: z.string().default('').description('Image generation provider id').volatile(),
  videoProvider: z.string().default('').description('Video generation provider id').volatile(),
})

export const inject = ['settings']

export function apply(ctx) {
  ctx.inject(['settings'], (child) => {
    child.effect(() => child.settings.configure({ auto: false }, ctx.fiber))
  })
}
