import { invoke } from "../host/core"
import { open as openDialog } from "../host/dialog"
import {
  FileCopy,
  FirmwareInfo,
  RawFeedItem,
  DataSlotFile,
  RootFile,
  SaveZipFile,
  Job,
  PocketPluginInfo,
  PlatformInfoJSON,
  PlatformId,
  UpdatersJSON,
} from "../types"
import { debug } from "../host/log"
import { path } from "../host/path"

export const invokeOpenPocket = async () => {
  const picked = await openDialog({
    directory: true,
    title: "Choose your Pocket's SD card",
  })
  if (!picked) return null
  return invokeOpenPocketFolder(picked)
}

export const invokeOpenPocketFolder = async (path: string) =>
  invoke<string | null>("open_pocket_folder", {
    pocketPath: path,
  })

export const invokeListFiles = async (path: string) =>
  invoke<string[]>("list_files", {
    path,
  })

export const invokeListFolders = async (path: string) =>
  invoke<string[]>("list_folders", {
    path,
  })

export const invokeReadTextFile = async (path: string) =>
  invoke<string>("read_text_file", {
    path,
  })

export const invokeReadBinaryFile = async (path: string) => {
  const file = await invoke<number[]>("read_binary_file", {
    path,
  })
  return new Uint8Array(file)
}

export const invokeWalkDirListFiles = async (
  path: string,
  extensions: string[],
  offPocket = false
) => {
  const files = await invoke<string[]>("walkdir_list_files", {
    path,
    extensions,
    offPocket,
  })
  files.sort((a, b) => a.localeCompare(b))
  return files
}

export const invokeSaveFile = async (path: string, buffer: Uint8Array) =>
  invoke<boolean>("save_file", {
    path,
    buffer: Array.prototype.slice.call(buffer),
  })

export const invokeFileExists = async (path: string) =>
  invoke<boolean>("file_exists", {
    path,
  })

export const invokeUninstallCore = async (
  coreName: string,
  everything = false
) =>
  invoke<boolean>("uninstall_core", {
    coreName,
    everything,
  })

export type UninstallItem = {
  path: string
  kind: "core" | "config" | "games" | "saves" | "platform"
  size: number
  fileCount: number
}

export const invokeUninstallPreview = (coreName: string, everything: boolean) =>
  invoke<UninstallItem[]>("uninstall_preview", { coreName, everything })

export const invokeListInstalledCores = () =>
  invoke<string[]>("list_installed_cores")

export const invokeBackupSaves = async (
  savePaths: string[],
  zipPath: string,
  maxCount: number
) => invoke<boolean>("backup_saves", { savePaths, zipPath, maxCount })

export const invokeListBackupSaves = async (backupPath: string) => {
  const { files, exists } = await invoke<{
    files: SaveZipFile[]
    exists: boolean
  }>("list_backup_saves", {
    backupPath,
  })
  return {
    files: [...files].sort((a, b) => a.last_modified - b.last_modified),
    exists,
  }
}

export const invokeListSavesInZip = async (zipPath: string) => {
  return invoke<SaveZipFile[]>("list_saves_in_zip", { zipPath })
}

export const invokeListSavesOnPocket = async () => {
  return invoke<SaveZipFile[]>("list_saves_on_pocket", {})
}

export const invokeRestoreZip = async (zipPath: string, filePath: string) => {
  return invoke<null>("restore_save", { zipPath, filePath })
}

export const invokeCreateFolderIfMissing = async (path: string) => {
  return invoke<boolean>("create_folder_if_missing", { path })
}

export const invokeDeleteFiles = async (paths: string[]) => {
  return invoke<boolean>("delete_files", { paths })
}

export const invokeCopyFiles = async (copies: FileCopy[]) => {
  return invoke<boolean>("copy_files", {
    copies: copies.map(({ origin, destination }) => [origin, destination]),
  })
}

export const invokeFindCleanableFiles = async (path: string) => {
  return invoke<string[]>("find_cleanable_files", { path })
}

export const invokeListInstancePackageableCores = async () => {
  return invoke<string[]>("list_instance_packageable_cores")
}

export const invokeRunPackagerForCore = async (coreName: string) => {
  return invoke<null>("run_packager_for_core", { coreName })
}

export const invokeGetNewsFeed = async () => {
  return invoke<RawFeedItem[]>("get_news_feed")
}

export const invokeBeginMisterSaveSyncSession = async (
  host: string,
  user: string,
  password: string
) => {
  return invoke<boolean>("begin_mister_sync_session", { host, user, password })
}

export const invokeFileMetadata = async (filePath: string) => {
  const metadata = await invoke<{ timestamp_secs: number; crc32: number }>(
    "get_file_metadata",
    {
      filePath,
    }
  )
  return { timestamp: metadata.timestamp_secs * 1000, crc32: metadata.crc32 }
}

export const invokeFileMTime = async (filePath: string) => {
  const mtime = await invoke<number>("get_file_metadata_mtime_only", {
    filePath,
  })
  return mtime * 1000
}

export const invokeFilesMTime = async (filePaths: string[]) => {
  const mtime = await invoke<(number | null)[]>("find_mtime_for_files", {
    fullFilePaths: filePaths,
  })

  return mtime.map((mtime, index) => ({
    path: filePaths[index],
    mtime: mtime ? mtime * 1000 : null,
  }))
}

export const invokeGetFirmwareVersionsList = async () => {
  const firmwares = await invoke<
    {
      version: string
      product: "pocket"
      url: string
      publishedAt: string
    }[]
  >("get_firmware_versions_list")

  const firmwaresWithDates = firmwares.map((f) => ({
    ...f,
    publishedAt: new Date(f.publishedAt),
  }))

  const sortedFirmwares = [...firmwaresWithDates].sort(
    (a, b) => b.publishedAt.getTime() - a.publishedAt.getTime()
  )

  return sortedFirmwares
}

export const invokeGetFirmwareDetails = async (version: string) => {
  const releaseNotes = await invoke<FirmwareInfo>(
    "get_firmware_release_notes",
    { version }
  )
  return releaseNotes
}

export const invokeDownloadFirmware = async (
  url: string,
  fileName: string,
  md5: string
) => {
  return await invoke<boolean>("download_firmware", { url, fileName, md5 })
}

export const invokeClearFileCache = async () => await invoke("clear_file_cache")

export const invokeListRootFiles = async (extensions?: string[]) =>
  await invoke<RootFile[]>("check_root_files", { extensions })

export const invokeFindRequiredFiles = async (
  coreId: string,
  includeAlts: boolean,
  archiveUrl: string
) =>
  await invoke<DataSlotFile[]>("find_required_files", {
    coreId,
    includeAlts,
    archiveUrl,
  })

export const invokeInstallArchiveFiles = async (
  files: DataSlotFile[],
  archiveUrl: string,
  turbo: boolean,
  jobId?: string
) =>
  await invoke<boolean>("install_archive_files", {
    files,
    archiveUrl,
    turbo,
    jobId,
  })

export const invokeSaveMultipleFiles = async (
  paths: string[],
  data: Uint8Array[]
) =>
  await invoke<boolean>("save_multiple_files", {
    paths,
    data: data.map((d) => Array.from(d)),
  })

export const invokeGetActiveJobs = async () =>
  await invoke<Job[]>("get_active_jobs")

export const invokeStopJob = async (jobId: string) =>
  await invoke<Job[]>("stop_job", { jobId })

export const invokeConvertAllPalFiles = async () =>
  await invoke<void>("downconvert_all_pal_files")

export const invokeConvertSinglePalFile = async (path: string) =>
  await invoke<void>("downconvert_single_pal_file", { palFilePath: path })

export const invokeMoveGame = async (sourcePath: string, destPath: string) => {
  if (sourcePath.startsWith(path.sep())) sourcePath = sourcePath.substring(1)
  if (destPath.startsWith(path.sep())) destPath = destPath.substring(1)

  await invoke<void>("move_game", { sourcePath, destPath })
}

export const invokeFolderSize = async (folder: string): Promise<number> => {
  return await invoke<number>("get_folder_size", { folder })
}

export const invokeListAndInstallPlugins = async (
  pluginUrls: string[],
  githubToken: string | null
): Promise<PocketPluginInfo[]> => {
  return await invoke<PocketPluginInfo[]>("list_and_install_plugins", {
    pluginUrls,
    githubToken,
  })
}

export const invokeRunPlugin = async (pluginId: string): Promise<void> => {
  return await invoke("run_plugin", {
    pluginId,
  })
}

export const invokeUninstallPlugin = async (
  pluginId: string
): Promise<void> => {
  return await invoke("uninstall_plugin", {
    pluginId,
  })
}

export const invokeKillPlugin = async (pluginId: string): Promise<void> => {
  return await invoke("kill_plugin", {
    pluginId,
  })
}

export const invokeAllPlatformData = async (): Promise<{
  active: Record<string, PlatformInfoJSON["platform"]>
  archived: Record<string, PlatformInfoJSON["platform"]>
}> => {
  return await invoke("all_platform_data")
}

export const invokeArchiveUnarchivePlatforms = async (
  archive: PlatformId[],
  unarchive: PlatformId[]
): Promise<void> => {
  return await invoke("archive_unarchive_platforms", { archive, unarchive })
}

export const invokeReadAllPlatformImages = async (): Promise<
  Record<PlatformId, Uint8Array>
> => {
  const result = await invoke<Record<PlatformId, number[]>>(
    "all_platform_images"
  )
  return Object.fromEntries(
    Object.entries(result).map(([id, data]) => [id, new Uint8Array(data)])
  )
}

export const invokeInstallAndUpdateCores = async (args: {
  updateList: string[]
  installList: string[]
  options: {
    retain_platform_files: boolean
    archive_url?: string
    include_alternate_files: boolean
    fast_downloads: boolean
    github_token?: string | null
  }
}): Promise<void> => {
  const result = await invoke<void>("install_and_update_cores", args)
}

export const invokeGetAllUpdatersFiles = async (): Promise<
  Record<string, UpdatersJSON>
> => {
  return await invoke<Record<string, UpdatersJSON>>("get_all_updaters_files")
}

// ---------- Pocket Manager additions ----------

export type CustomSource = {
  kind: "github" | "feed"
  value: string
  prerelease: boolean
}

export const invokeListCustomSources = () =>
  invoke<CustomSource[]>("list_custom_sources")

export const invokeAddCustomSource = (
  kind: CustomSource["kind"],
  value: string,
  prerelease: boolean
) => invoke<CustomSource[]>("add_custom_source", { kind, value, prerelease })

export const invokeRemoveCustomSource = (value: string) =>
  invoke<CustomSource[]>("remove_custom_source", { value })

export type OrphanRisk = "config" | "coreFiles" | "empty" | "userData"

export type OrphanItem = {
  path: string
  isDir: boolean
  risk: OrphanRisk
  reason: string
  size: number
  fileCount: number
  selectedByDefault: boolean
}

export type OrphanScan = {
  items: OrphanItem[]
  installedCores: string[]
  platformsInUse: string[]
  unreadableCores: string[]
}

export const invokeScanForOrphans = () => invoke<OrphanScan>("scan_for_orphans")

export const invokeRemoveOrphans = (paths: string[], backup: boolean) =>
  invoke<{
    removed: string[]
    failed: [string, string][]
    backupFolder: string | null
  }>("remove_orphans", { paths, backup })

export type DiscoveredRepo = {
  fullName: string
  description: string | null
  stars: number
  pushedAt: string | null
  isFork: boolean
  foundBy: "fork" | "search"
  releaseName: string | null
  releaseDate: string | null
  prerelease: boolean
  zipName: string | null
}

export const invokeDiscoverCoreRepos = (args: {
  repo: string | null
  terms: string[]
  exclude: string[]
  githubToken: string | null
  force?: boolean
}) =>
  invoke<{
    repos: DiscoveredRepo[]
    unchecked: number
    warning: string | null
  }>("discover_core_repos", args)

// ---------- background downloads ----------

export type TransferDestination = "card" | "queue"
export type TransferStatus =
  | "waiting"
  | "running"
  | "done"
  | "failed"
  | "cancelled"

export type TransferTask = {
  id: number
  kind: "core" | "required_files" | "push"
  coreId: string | null
  label: string
  destination: TransferDestination
  status: TransferStatus
  progress: number | null
  detail: string | null
  error: string | null
  bytesDone: number
  addedAt: number
}

export type TransfersSnapshot = {
  tasks: TransferTask[]
  queue: {
    dir: string
    items: { coreId: string | null; label: string; bytes: number; addedAt: number }[]
    fileCount: number
    bytes: number
  }
  settings: {
    destination: TransferDestination
    queueDir: string | null
    defaultQueueDir: string
  }
}

export type RequiredFilesOptions = {
  archiveUrl: string
  includeAlts: boolean
  turbo: boolean
}

export const invokeTransfersSnapshot = () =>
  invoke<TransfersSnapshot>("transfers_snapshot")

export const invokeTransfersSetSettings = (
  destination: TransferDestination,
  queueDir: string | null
) =>
  invoke<TransfersSnapshot>("transfers_set_settings", {
    destination,
    queueDir,
  })

export const invokeTransfersAddCore = (args: {
  coreId: string
  label: string
  url: string
  update: boolean
  retainPlatformFiles?: boolean
  githubToken?: string | null
  required?: RequiredFilesOptions | null
  destination?: TransferDestination
}) => invoke<number>("transfers_add_core", args)

export const invokeTransfersAddRequiredFiles = (args: {
  coreId: string
  label: string
  files: DataSlotFile[]
  archiveUrl: string
  turbo?: boolean
  destination?: TransferDestination
}) => invoke<number>("transfers_add_required_files", args)

export const invokeTransfersPush = () => invoke<number>("transfers_push")
export const invokeTransfersCancel = (id: number) =>
  invoke<void>("transfers_cancel", { id })
export const invokeTransfersClearFinished = () =>
  invoke<void>("transfers_clear_finished")
export const invokeTransfersDiscardQueue = () =>
  invoke<void>("transfers_discard_queue")

export type Popularity = {
  counts: Record<string, number>
  unchecked: string[]
  warning: string | null
}

export const invokeCorePopularity = (
  repos: string[],
  githubToken: string | null
) => invoke<Popularity>("core_popularity", { repos, githubToken })
