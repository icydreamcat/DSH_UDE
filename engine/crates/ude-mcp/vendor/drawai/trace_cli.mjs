// Thin JSON facade over drawai's pure trace core. MIT, see LICENSE.
import { readFileSync } from 'node:fs'
import { decodeRaster } from './raster.js'
import { traceRasterToSvg } from './trace-image.js'

const args = process.argv.slice(2)
const input = args[0]
const options = JSON.parse(args[1] || '{}')
const raster = await decodeRaster(readFileSync(input))
const result = traceRasterToSvg(raster, { ...options, includeDrawing: true })
process.stdout.write(JSON.stringify({
  drawing: result.drawing,
  metrics: result.metrics,
  svgChars: result.svg.length,
}))
