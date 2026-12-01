// UI stack spike benchmark (ADR 0007). Drives both production builds in
// Playwright WebKit (headless) and measures the WebKit content process.
//
//   node bench.mjs <react|svelte> <url> [streamSeconds=300]
//
// Memory: `vmmap -summary <pid>` "Physical footprint" (= Activity Monitor
// "Memory") and `ps` RSS of com.apple.WebKit.WebContent from the Playwright
// build. WebKit has no performance.memory; JS heap is approximated by the dirty
// size of the "JS VM Gigacage" + "WebKit Malloc" regions (JSC + bmalloc).
// Frames: requestAnimationFrame deltas in the page (window.__lh, src/shared/bench.ts).

import { execSync } from 'node:child_process'
import { createRequire } from 'node:module'
import { writeFileSync } from 'node:fs'
import { loadavg } from 'node:os'

const require = createRequire(new URL('../ui-react/package.json', import.meta.url))
const { webkit } = require('@playwright/test')

const [name, url, streamSecArg, outName] = process.argv.slice(2)
const streamSec = Number(streamSecArg ?? 300)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

function webContentPid() {
  const pids = execSync("pgrep -f 'ms-playwright/.*WebContent'").toString().trim().split('\n')
  if (pids.length !== 1) throw new Error(`expected one WebContent process, got ${pids.join(',')}`)
  return pids[0]
}

function toMB(s) {
  const m = /([\d.]+)([KMG])/.exec(s)
  if (!m) return NaN
  return Number(m[1]) * { K: 1 / 1024, M: 1, G: 1024 }[m[2]]
}

function memory(pid) {
  const v = execSync(`vmmap -summary ${pid} 2>/dev/null`).toString()
  const footprint = toMB(/Physical footprint:\s+(\S+)/.exec(v)[1])
  const region = (label) => {
    const line = v.split('\n').find((l) => l.startsWith(label + ' '))
    // columns: VIRTUAL RESIDENT DIRTY ...
    return line ? toMB(line.slice(label.length).trim().split(/\s+/)[2]) : 0
  }
  const jsHeap = region('JS VM Gigacage') + region('WebKit Malloc')
  const [rssKb, cpu] = execSync(`ps -o rss=,time= -p ${pid}`).toString().trim().split(/\s+/)
  return { footprintMB: round(footprint), rssMB: round(Number(rssKb) / 1024), jsHeapMB: round(jsHeap), cpu }
}

function cpuSeconds(t) {
  const parts = t.split(':').map(Number)
  return parts.reduce((acc, x) => acc * 60 + x, 0)
}

const round = (x) => Math.round(x * 10) / 10

async function fresh() {
  const browser = await webkit.launch()
  const page = await browser.newPage({ viewport: { width: 1100, height: 800 } })
  await page.goto(url)
  await page.waitForFunction(() => !!window.__lh)
  await sleep(2000)
  return { browser, page, pid: webContentPid() }
}

const out = { name, url, date: new Date().toISOString(), loadStart: loadavg()[0] }

// 0. about:blank baseline.
{
  const browser = await webkit.launch()
  const page = await browser.newPage()
  await page.goto('about:blank')
  await sleep(2000)
  out.blank = memory(webContentPid())
  await browser.close()
}

// 1. Empty chat after load.
{
  const { browser, page, pid } = await fresh()
  out.empty = memory(pid)

  // 2. 1000 messages: render time, memory, scroll and stream frame times.
  out.seed1000ms = round(await page.evaluate(() => window.__lh.seedTimed(1000)))
  await sleep(3000)
  out.seed1000 = memory(pid)
  out.seed1000count = await page.evaluate(() => window.__lh.count())
  out.scroll1000 = await page.evaluate(() => window.__lh.scrollTop(60))
  await page.evaluate(() => {
    const el = document.querySelector('[data-testid="scroller"]')
    el.scrollTop = el.scrollHeight
  })
  await sleep(500)
  const cpu0 = memory(pid).cpu
  await page.evaluate(() => window.__lh.startFrames())
  out.stream1000replies = await page.evaluate(() => window.__lh.streamFor(15000))
  out.stream1000frames = await page.evaluate(() => window.__lh.stopFrames())
  await sleep(3000)
  out.seed1000afterStream = memory(pid)
  out.stream1000CpuSec = round(cpuSeconds(out.seed1000afterStream.cpu) - cpuSeconds(cpu0))
  await browser.close()
}

// 3. Streaming for N seconds from an empty chat (memory sampled every 60 s).
{
  const { browser, page, pid } = await fresh()
  const start = memory(pid)
  out.streamStart = start
  out.streamSamples = []
  await page.evaluate(() => window.__lh.startFrames())
  const run = page.evaluate((ms) => window.__lh.streamFor(ms), streamSec * 1000)
  for (let s = 60; s <= streamSec; s += 60) {
    await sleep(60_000)
    out.streamSamples.push({ s, ...memory(pid) })
  }
  out.streamReplies = await run
  out.streamFrames = await page.evaluate(() => window.__lh.stopFrames())
  out.streamMessages = await page.evaluate(() => window.__lh.count())
  await sleep(5000)
  const end = memory(pid)
  out.streamEnd = end
  out.streamCpuSec = cpuSeconds(end.cpu) - cpuSeconds(start.cpu)
  await browser.close()
}

out.loadEnd = loadavg()[0]
const file = new URL(`./${outName ?? `results-${name}`}.json`, import.meta.url)
writeFileSync(file, JSON.stringify(out, null, 2) + '\n')
console.log(JSON.stringify(out, null, 2))
