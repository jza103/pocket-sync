import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"
import { createStore } from "jotai"
import { atomWithAppLocalStorage } from "./jotai"
import { mockInvoke } from "../host/transport"

const FILE_NAME = "test-atom"
const STORED_NAME = `${FILE_NAME}.json`

type Call = { cmd: string; args: Record<string, unknown> }

let calls: Call[]
let fileContent: string | null

const callsFor = (cmd: string) => calls.filter((call) => call.cmd === cmd)

beforeEach(() => {
  calls = []
  fileContent = null

  mockInvoke((cmd, args) => {
    calls.push({ cmd, args })
    switch (cmd) {
      case "app_storage_read":
        return fileContent
      case "app_storage_write":
        return null
      default:
        throw new Error(`Unexpected call: ${cmd}`)
    }
  })
})

afterEach(() => {
  mockInvoke(null)
  vi.restoreAllMocks()
})

describe("atomWithAppLocalStorage", () => {
  it("returns the initial value when no file exists", async () => {
    const target = atomWithAppLocalStorage(FILE_NAME, { enabled: false })
    const store = createStore()

    expect(await store.get(target)).toEqual({ enabled: false })
    expect(callsFor("app_storage_read")).toEqual([
      { cmd: "app_storage_read", args: { name: STORED_NAME } },
    ])
  })

  it("returns the file contents when the file exists", async () => {
    fileContent = JSON.stringify({ enabled: true })
    const target = atomWithAppLocalStorage(FILE_NAME, { enabled: false })
    const store = createStore()

    expect(await store.get(target)).toEqual({ enabled: true })
  })

  it("falls back to the initial value and warns when the file contents are invalid JSON", async () => {
    fileContent = "not valid json {"
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {})
    const target = atomWithAppLocalStorage(FILE_NAME, { enabled: false })
    const store = createStore()

    expect(await store.get(target)).toEqual({ enabled: false })
    expect(warn).toHaveBeenCalledTimes(1)
  })

  it("writes pretty-printed JSON and serves later reads from memory", async () => {
    const target = atomWithAppLocalStorage<{ enabled: boolean }>(FILE_NAME, {
      enabled: false,
    })
    const store = createStore()

    await store.set(target, { enabled: true })

    expect(callsFor("app_storage_write")).toEqual([
      {
        cmd: "app_storage_write",
        args: {
          name: STORED_NAME,
          contents: JSON.stringify({ enabled: true }, null, 2),
        },
      },
    ])

    // reads after the write come from memory, not the file system
    expect(await store.get(target)).toEqual({ enabled: true })
    expect(callsFor("app_storage_read")).toHaveLength(0)
  })
})
