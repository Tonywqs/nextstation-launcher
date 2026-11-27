import { useState } from "react"
import { Button, Card, Divider, KeyValue, PageChrome, PageHeader, Panel, Section, SubDock, Tag } from "../ui"
import { IconExternal } from "../components/Icons"
import { BrandMark } from "../components/BrandMark"
import { t } from "../i18n"
import { currentVersion } from "../data/update"

type View = "version" | "changelog" | "credits"

const changelog = [
  {
    version: "v0.1.0",
    date: "2026-11-23",
    items: ["about.changelog.firstRelease"],
  },
]

export function AboutPage() {
  const [view, setView] = useState<View>("version")

  return (
    <>
      <PageChrome>
        <PageHeader title={t("about.title")} meta={t("about.meta")} />

        <SubDock
          value={view}
          onChange={setView}
          items={[
            { value: "version", label: t("about.tabs.version") },
            { value: "changelog", label: t("about.tabs.changelog") },
            { value: "credits", label: t("about.tabs.credits") },
          ]}
        />
      </PageChrome>

      {view === "version" ? (
        <div className="grid gap-3 lg:grid-cols-[1.2fr_1fr]">
          <Card padded>
            <div className="flex items-start justify-between gap-4">
              <div>
                <div className="flex items-center gap-2.5">
                  <BrandMark size={40} className="text-ink" />
                  <span className="text-[15px] font-medium text-ink">NextStation Launcher</span>
          <Tag tone="neutral">{currentVersion}</Tag>
                </div>
                <p className="mt-1.5 max-w-[420px] text-[12px] leading-relaxed text-ink-dim">
                  {t("about.tagline")}
                </p>
              </div>
              <Button size="sm" variant="primary">
                {t("about.checkUpdates")}
              </Button>
            </div>

            <Divider className="my-4" />

            <Panel className="px-4 py-2">
              <KeyValue k={t("about.info.program")} v={<span className="font-mono text-[11.5px]">.\</span>} />
              <KeyValue k={t("about.info.data")} v={<span className="font-mono text-[11.5px]">.\data\</span>} />
              <KeyValue k={t("about.info.runtime")} v={t("about.runtimeValue")} />
              <KeyValue k={t("about.info.channel")} v={t("about.channelValue")} />
              <KeyValue
                k={t("about.info.buildTime")}
                v={<span className="font-mono text-[11.5px]">{__BUILD_TIME__}</span>}
              />
            </Panel>
          </Card>

          <Section title={t("about.links.title")}>
            <Card className="divide-y divide-line-soft overflow-hidden">
              {[
                t("about.links.home"),
                t("about.links.feedback"),
                t("about.links.license"),
                t("about.links.community"),
              ].map((label) => (
                <button
                  key={label}
                  type="button"
                  className="flex w-full items-center justify-between px-4 py-2.5 text-left transition-colors hover:bg-white/[0.03]"
                >
                  <span className="text-[12.5px] text-ink">{label}</span>
                  <IconExternal size={13} className="text-ink-faint" />
                </button>
              ))}
            </Card>
          </Section>
        </div>
      ) : null}

      {view === "changelog" ? (
        <div className="flex flex-col gap-3">
          {changelog.map((c) => (
            <Card key={c.version} padded>
              <div className="flex items-center gap-2">
                <span className="font-mono text-[13px] text-ink">{c.version}</span>
                <span className="text-[11px] text-ink-faint">{c.date}</span>
              </div>
              <ul className="mt-2.5 space-y-1.5">
                {c.items.map((itemKey) => (
                  <li key={itemKey} className="flex gap-2 text-[12px] leading-relaxed text-ink-dim">
                <span className="mt-[7px] h-[3px] w-[3px] shrink-0 rounded-xs bg-primary/70" />
                    <span>{t(itemKey)}</span>
                  </li>
                ))}
              </ul>
            </Card>
          ))}
          <p className="px-1 text-[11.5px] text-ink-faint">
            {t("about.changelog.note")}
          </p>
        </div>
      ) : null}

      {view === "credits" ? (
        <div className="grid gap-3 lg:grid-cols-2">
          <Card padded>
            <div className="text-[12.5px] text-ink">{t("about.credits.title")}</div>
            <p className="mt-2 text-[11.5px] leading-relaxed text-ink-dim">
              {t("about.credits.text")}
            </p>
            <Divider className="my-3" />
            <p className="text-[11.5px] leading-relaxed text-ink-faint">
              {t("about.credits.footnote")}
            </p>
          </Card>

          <Card className="divide-y divide-line-soft overflow-hidden">
            {[
              { n: "Tauri", l: "MIT / Apache-2.0" },
              { n: "React", l: "MIT" },
              { n: "Tailwind CSS", l: "MIT" },
              { n: "Rusqlite / SQLite", l: "MIT / Public Domain" },
              { n: "serde · tokio · rayon", l: "MIT / Apache-2.0" },
            ].map((d) => (
              <div key={d.n} className="flex items-center justify-between px-4 py-2.5">
                <span className="text-[12.5px] text-ink">{d.n}</span>
                <span className="font-mono text-[11px] text-ink-faint">{d.l}</span>
              </div>
            ))}
          </Card>
        </div>
      ) : null}
    </>
  )
}
