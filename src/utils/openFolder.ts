import { path } from "../host/path"
import { openPath } from "../host/opener"

export const openFolder = async (folderPath: string) => {
  const sep = path.sep()
  const platformPath = folderPath.replace(":\\/", ":\\").replaceAll("/", sep)
  openPath(platformPath)
}
