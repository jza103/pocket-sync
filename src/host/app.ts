import { hostEnv } from "./transport"

export const getVersion = async () => hostEnv().version
