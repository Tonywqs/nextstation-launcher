import { useEffect, useState } from "react"
import { Dialog, Input, Tag } from "../ui"
import { IconFile } from "./Icons"
import { t } from "../i18n"

/** `import_pack_preview` 的返回，字段与 Rust 侧一一对应。 */
export type PackPreview = {
  kind: string
  name: string
  versionName: string
  minecraft: string
  loader: string
  loaderVersion: string
  files: number
  pending: number
  overrides: string[]
  sizeBytes: number
  warnings: string[]
}

/** `import_pack_run` 的返回。 */
export type ImportResult = {
  instanceId: string
  name: string
  pending: number
  overrideFiles: number
}

/** Rust 的 `ImportError`：只展示 code 对应的文案，detail 进日志。 */
export type ImportErrorInfo = { code: string; detail: string }

export function formatSize(bytes: number): string {
  if (bytes <= 0) return "0 B"
  const mb = bytes / (1024 * 1024)
  if (mb >= 1024) return `${(mb / 1024).toFixed(1)} GB`
  if (mb >= 1) return `${mb.toFixed(1)} MB`
  return `${Math.max(1, Math.round(bytes / 1024))} KB`
}

export function errorMessage(code: string): string {
  const key = `install.errors.${code}`
  const text = t(key)
  return text === key ? t("install.errors.unknown") : text
}

/** 拖拽到任意窗口时出现的全屏投放遮罩。 */
export function DropOverlay({ active }: { active: boolean }) {
  if (!active) return null
  return (
    <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-black/60 px-6">
      <div className="flex w-full max-w-[520px] flex-col items-center gap-3 rounded-2xl border-2 border-dashed border-primary/55 bg-surface-solid px-8 py-12 text-center">
        <span className="flex h-12 w-12 items-center justify-center rounded-lg bg-primary/[0.12] text-primary">
          <IconFile size={22} />
        </span>
        <p className="text-[15px] font-medium text-ink">{t("install.dropTitle")}</p>
        <p className="max-w-[360px] text-balance text-[12px] leading-relaxed text-ink-dim">
          {t("install.dropDesc")}
        </p>
        <div className="mt-1 flex flex-wrap items-center justify-center gap-1.5">
          {[".mrpack", ".zip"].map((x) => (
            <Tag key={x} tone="neutral">
              {x}
            </Tag>
          ))}
        </div>
      </div>
    </div>
  )
}

function MetaRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-4">
      <span className="text-[11.5px] text-ink-faint">{label}</span>
      <span className="truncate font-mono text-[12px] text-ink-dim">{value}</span>
    </div>
  )
}

/** 导入确认：先展示解析结果，解析失败就只展示错误码文案。 */
export function InstallPackDialog({
  filePath,
  preview,
  error,
  busy,
  onCancel,
  onConfirm,
}: {
  filePath: string | null
  preview: PackPreview | null
  error: ImportErrorInfo | null
  busy: boolean
  onCancel: () => void
  onConfirm: (instanceName: string) => void
}) {
  const [name, setName] = useState("")

  useEffect(() => {
    if (!preview) return
    // 目录名由后端统一拼成「包名-版本」，这里只填包名。
    setName(preview.name)
  }, [preview])

  if (!filePath) return null

  const fileName = filePath.split(/[\\/]/).pop() ?? filePath
  const ready = !!preview && !error && !busy
  const loaderText = preview
    ? [preview.loader, preview.loaderVersion].filter(Boolean).join(" ")
    : ""

  return (
    <Dialog
      open
      title={
        error
          ? t("install.previewFailed")
          : preview
            ? t("install.previewTitle")
            : t("install.reading")
      }
      desc={busy ? t("install.busyNote") : undefined}
      confirmLabel={busy ? t("install.importing") : t("install.confirmImport")}
      cancelLabel={t("common.cancel")}
      confirmDisabled={!ready}
      onCancel={onCancel}
      onConfirm={() => {
        if (!ready || !preview) return
        onConfirm(name.trim() || preview.name)
      }}
    >
      <div className="flex items-center gap-2.5 rounded-lg border border-line-soft bg-bg px-3 py-2.5">
        <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md bg-bg-elev3 text-ink-faint">
          <IconFile size={15} />
        </span>
        <div className="min-w-0 flex-1">
          <div className="truncate font-mono text-[12px] text-ink">{fileName}</div>
          <div className="mt-0.5 flex items-center gap-2 text-[11px] text-ink-faint">
            {preview ? <span>{formatSize(preview.sizeBytes)}</span> : null}
            {preview ? (
              <Tag tone="primary">
                {preview.kind === "curseforge" ? "CurseForge" : "Modrinth"}
              </Tag>
            ) : null}
          </div>
        </div>
      </div>

      {error ? (
        <div className="mt-3 rounded-lg border border-line-soft bg-bg px-3 py-2.5">
          <p className="text-[12px] leading-relaxed text-ink">{errorMessage(error.code)}</p>
        </div>
      ) : null}

      {preview ? (
        <>
          <div className="mt-3 flex flex-col gap-1.5 rounded-lg border border-line-soft bg-bg px-3 py-2.5">
            <MetaRow label={t("install.fieldMc")} value={preview.minecraft || "—"} />
            <MetaRow label={t("install.fieldLoader")} value={loaderText || "Vanilla"} />
            <MetaRow
              label={t("install.fieldFiles")}
              value={t("install.filesValue", { count: preview.files })}
            />
            {preview.pending > 0 ? (
              <MetaRow
                label={t("install.fieldPending")}
                value={t("install.filesValue", { count: preview.pending })}
              />
            ) : null}
          </div>

          {preview.warnings.length ? (
            <div className="mt-3 flex flex-col gap-1 rounded-lg border border-line-soft bg-bg px-3 py-2.5">
              <span className="text-[11.5px] text-ink-faint">{t("install.warnTitle")}</span>
              {preview.warnings.map((code) => (
                <p key={code} className="text-[11.5px] leading-relaxed text-ink-dim">
                  {t(`install.warn.${code}`)}
                </p>
              ))}
            </div>
          ) : null}

          <label className="mt-3 flex flex-col gap-1.5">
            <span className="text-[11.5px] text-ink-dim">{t("install.fieldName")}</span>
            <Input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={preview.name}
              disabled={busy}
            />
          </label>
        </>
      ) : null}
    </Dialog>
  )
}
