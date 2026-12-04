import { apiFetch } from "./transport"

// Requests that a web page can't make directly because of CORS go through
// the exe (this is what Tauri's http plugin did).
export const fetch = async (
  input: string | URL,
  init: RequestInit & { connectTimeout?: number } = {}
): Promise<Response> => {
  const headers: Record<string, string> = {}
  new Headers(init.headers ?? {}).forEach((v, k) => (headers[k] = v))
  return apiFetch("/http", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      url: input.toString(),
      method: init.method ?? "GET",
      headers,
      body: typeof init.body === "string" ? init.body : undefined,
    }),
  })
}
