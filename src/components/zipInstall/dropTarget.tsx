import { useEffect } from "react"
import { apiFetch, invoke } from "../../host/transport"

// The desktop app received dropped files from the OS. In the browser the
// dropped .zip is uploaded to the exe, which then runs the same install flow.
export const ZipDropTarget = () => {
  useEffect(() => {
    const onDragOver = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes("Files")) e.preventDefault()
    }
    const onDrop = async (e: DragEvent) => {
      const files = [...(e.dataTransfer?.files ?? [])]
      if (files.length === 0) return
      e.preventDefault()
      const zip = files.find((f) => f.name.toLowerCase().endsWith(".zip"))
      if (!zip) return
      const response = await apiFetch(
        `/upload?name=${encodeURIComponent(zip.name)}`,
        { method: "POST", body: zip }
      )
      if (!response.ok) {
        console.error("upload failed", await response.text())
        return
      }
      const path = (await response.json()) as string
      await invoke("install_dropped_zip", { path })
    }
    window.addEventListener("dragover", onDragOver)
    window.addEventListener("drop", onDrop)
    return () => {
      window.removeEventListener("dragover", onDragOver)
      window.removeEventListener("drop", onDrop)
    }
  }, [])
  return null
}
