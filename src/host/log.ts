// Logging goes to the browser console; the exe keeps its own log file in
// data/logs next to it.
export const trace = async (msg: string) => console.debug(msg)
export const debug = async (msg: string) => console.debug(msg)
export const info = async (msg: string) => console.info(msg)
export const warn = async (msg: string) => console.warn(msg)
export const error = async (msg: string) => console.error(msg)
