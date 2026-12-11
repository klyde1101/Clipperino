import { useMemo, useState } from "react";
import { Check, Search } from "lucide-react";
import type { MediaAnalysis } from "../types";
import {
  formatBitrate,
  formatBytes,
  formatSampleRate,
} from "../lib/formatters";

interface FormatMatrixProps {
  analysis: MediaAnalysis;
  selectedVideoIds: Set<string>;
  selectedAudioIds: Set<string>;
  selectedSubIds: Set<string>;
  onToggleVideo: (id: string) => void;
  onToggleAudio: (id: string) => void;
  onToggleSub: (id: string) => void;
  onClearColumn: (col: "video" | "audio" | "subtitle") => void;
}

export function FormatMatrix({
  analysis,
  selectedVideoIds,
  selectedAudioIds,
  selectedSubIds,
  onToggleVideo,
  onToggleAudio,
  onToggleSub,
  onClearColumn,
}: FormatMatrixProps) {
  const [subQuery, setSubQuery] = useState("");
  const [subFilter, setSubFilter] = useState<"all" | "manual" | "auto">("all");

  const filteredSubs = useMemo(() => {
    const q = subQuery.trim().toLowerCase();
    return analysis.subtitleTracks.filter((s) => {
      if (subFilter === "manual" && s.isAuto) return false;
      if (subFilter === "auto" && !s.isAuto) return false;
      if (!q) return true;
      return (
        s.langCode.toLowerCase().includes(q) ||
        s.langName.toLowerCase().includes(q) ||
        s.ext.toLowerCase().includes(q)
      );
    });
  }, [analysis.subtitleTracks, subFilter, subQuery]);

  const manualSubCount = useMemo(
    () => analysis.subtitleTracks.filter((s) => !s.isAuto).length,
    [analysis.subtitleTracks]
  );

  return (
    <div
      className="flex-1 min-h-0 grid grid-cols-1 md:grid-cols-3 divide-y md:divide-y-0 md:divide-x overflow-hidden"
      style={{
        borderColor: "var(--border-hairline)",
      }}
    >
      {/* COLUMN 01 — VIDEO */}
      <section
        className="flex flex-col min-h-0 overflow-hidden"
        style={{
          backgroundColor: "var(--bg-canvas)",
          borderColor: "var(--border-hairline)",
        }}
      >
        <ColumnHeader
          index="01"
          title="VIDEO"
          subtitle="DIRECT / REMUX -C COPY"
          totalCount={analysis.videoFormats.length}
          selectedCount={selectedVideoIds.size}
          onClear={() => onClearColumn("video")}
        />
        <div className="flex-1 overflow-y-auto divide-y" style={{ borderColor: "var(--border-hairline)" }}>
          {analysis.videoFormats.length === 0 ? (
            <EmptyColumn message="NO VIDEO STREAMS AVAILABLE" />
          ) : (
            analysis.videoFormats.map((fmt) => {
              const checked = selectedVideoIds.has(fmt.id);
              return (
                <button
                  key={fmt.id}
                  type="button"
                  onClick={() => onToggleVideo(fmt.id)}
                  className="w-full text-left px-3.5 py-2.5 flex items-center gap-3 transition-colors cursor-pointer group"
                  style={{
                    backgroundColor: checked
                      ? "var(--accent-soft)"
                      : "transparent",
                    borderColor: "var(--border-hairline)",
                  }}
                >
                  <SwissCheckbox checked={checked} />
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="font-mono-tabular font-semibold text-xs tracking-tight">
                        {fmt.resolution}
                      </span>
                      <span
                        className="font-mono-tabular text-[0.68rem] px-1.5 py-0.5 border rounded-[2px] uppercase"
                        style={{
                          borderColor: "var(--border-hairline)",
                          backgroundColor: "var(--bg-surface)",
                          color: "var(--text-primary)",
                        }}
                      >
                        .{fmt.ext}
                      </span>
                      <span
                        className="font-mono-tabular text-[0.68rem] uppercase"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        {fmt.vcodec}
                      </span>
                    </div>
                    <div className="mt-1 flex items-center gap-2 text-[0.68rem] font-mono-tabular uppercase">
                      <span
                        className="px-1 py-0.25 rounded-[1px]"
                        style={{
                          backgroundColor: fmt.isProgressive
                            ? "var(--bg-elevated)"
                            : "var(--bg-surface)",
                          color: fmt.isProgressive
                            ? "var(--status-ok)"
                            : "var(--text-secondary)",
                          border: "1px solid var(--border-hairline)",
                        }}
                      >
                        {fmt.isProgressive ? "PROGRESSIVE" : "REMUX -C COPY"}
                      </span>
                      {fmt.acodec && (
                        <span style={{ color: "var(--text-muted)" }}>
                          +{fmt.acodec}
                        </span>
                      )}
                      {fmt.tbrKbps && (
                        <span style={{ color: "var(--text-muted)" }}>
                          {formatBitrate(fmt.tbrKbps)}
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="text-right shrink-0">
                    <div
                      className="font-mono-tabular text-xs font-medium"
                      style={{
                        color: checked ? "var(--accent)" : "var(--text-primary)",
                      }}
                    >
                      {formatBytes(fmt.filesizeBytes)}
                    </div>
                    <div
                      className="font-mono-tabular text-[0.68rem]"
                      style={{ color: "var(--text-muted)" }}
                    >
                      ID {fmt.formatId}
                    </div>
                  </div>
                </button>
              );
            })
          )}
        </div>
      </section>

      {/* COLUMN 02 — AUDIO ONLY */}
      <section
        className="flex flex-col min-h-0 overflow-hidden"
        style={{
          backgroundColor: "var(--bg-canvas)",
          borderColor: "var(--border-hairline)",
        }}
      >
        <ColumnHeader
          index="02"
          title="AUDIO ONLY"
          subtitle="RAW .M4A / .WEBM"
          totalCount={analysis.audioFormats.length}
          selectedCount={selectedAudioIds.size}
          onClear={() => onClearColumn("audio")}
        />
        <div className="flex-1 overflow-y-auto divide-y" style={{ borderColor: "var(--border-hairline)" }}>
          {analysis.audioFormats.length === 0 ? (
            <EmptyColumn message="NO RAW AUDIO-ONLY STREAMS" />
          ) : (
            analysis.audioFormats.map((aud) => {
              const checked = selectedAudioIds.has(aud.id);
              return (
                <button
                  key={aud.id}
                  type="button"
                  onClick={() => onToggleAudio(aud.id)}
                  className="w-full text-left px-3.5 py-2.5 flex items-center gap-3 transition-colors cursor-pointer"
                  style={{
                    backgroundColor: checked
                      ? "var(--accent-soft)"
                      : "transparent",
                    borderColor: "var(--border-hairline)",
                  }}
                >
                  <SwissCheckbox checked={checked} />
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="font-mono-tabular font-semibold text-xs">
                        {formatBitrate(aud.abrKbps)}
                      </span>
                      <span
                        className="font-mono-tabular text-[0.68rem] px-1.5 py-0.5 border rounded-[2px] uppercase"
                        style={{
                          borderColor: "var(--border-hairline)",
                          backgroundColor: "var(--bg-surface)",
                          color: "var(--text-primary)",
                        }}
                      >
                        .{aud.ext}
                      </span>
                      <span
                        className="font-mono-tabular text-[0.68rem] uppercase"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        {aud.acodec}
                      </span>
                    </div>
                    <div className="mt-1 flex items-center gap-2 text-[0.68rem] font-mono-tabular uppercase">
                      <span
                        className="px-1 py-0.25 rounded-[1px]"
                        style={{
                          backgroundColor: "var(--bg-surface)",
                          color: "var(--status-ok)",
                          border: "1px solid var(--border-hairline)",
                        }}
                      >
                        RAW STREAM
                      </span>
                      {aud.asrHz && (
                        <span style={{ color: "var(--text-muted)" }}>
                          {formatSampleRate(aud.asrHz)}
                        </span>
                      )}
                      {aud.language && (
                        <span style={{ color: "var(--text-muted)" }}>
                          {aud.language}
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="text-right shrink-0">
                    <div
                      className="font-mono-tabular text-xs font-medium"
                      style={{
                        color: checked ? "var(--accent)" : "var(--text-primary)",
                      }}
                    >
                      {formatBytes(aud.filesizeBytes)}
                    </div>
                    <div
                      className="font-mono-tabular text-[0.68rem]"
                      style={{ color: "var(--text-muted)" }}
                    >
                      ID {aud.formatId}
                    </div>
                  </div>
                </button>
              );
            })
          )}
        </div>
      </section>

      {/* COLUMN 03 — SUBTITLES */}
      <section
        className="flex flex-col min-h-0 overflow-hidden"
        style={{
          backgroundColor: "var(--bg-canvas)",
          borderColor: "var(--border-hairline)",
        }}
      >
        <ColumnHeader
          index="03"
          title="SUBTITLES"
          subtitle="RAW .VTT / .SRT"
          totalCount={analysis.subtitleTracks.length}
          selectedCount={selectedSubIds.size}
          onClear={() => onClearColumn("subtitle")}
        />

        {/* Compact Subtitle Filter Bar */}
        {analysis.subtitleTracks.length > 0 && (
          <div
            className="px-3 py-2 border-b flex items-center gap-2 shrink-0"
            style={{
              borderColor: "var(--border-hairline)",
              backgroundColor: "var(--bg-subtle)",
            }}
          >
            <div
              className="flex-1 flex items-center gap-1.5 px-2 h-7 border rounded-[2px]"
              style={{
                borderColor: "var(--border-hairline)",
                backgroundColor: "var(--bg-canvas)",
              }}
            >
              <Search
                className="w-3 h-3 shrink-0"
                style={{ color: "var(--text-muted)" }}
              />
              <input
                type="text"
                value={subQuery}
                onChange={(e) => setSubQuery(e.target.value)}
                placeholder="Filter lang..."
                className="w-full bg-transparent text-xs outline-none font-mono-tabular"
                style={{ color: "var(--text-primary)" }}
              />
            </div>
            <div
              className="flex border rounded-[2px] overflow-hidden shrink-0"
              style={{ borderColor: "var(--border-hairline)" }}
            >
              {(["all", "manual", "auto"] as const).map((tab) => {
                const active = subFilter === tab;
                return (
                  <button
                    key={tab}
                    type="button"
                    onClick={() => setSubFilter(tab)}
                    className="px-2 h-7 text-[0.68rem] font-mono-tabular uppercase cursor-pointer transition-colors"
                    style={{
                      backgroundColor: active
                        ? "var(--accent)"
                        : "var(--bg-surface)",
                      color: active ? "var(--accent-fg)" : "var(--text-secondary)",
                    }}
                  >
                    {tab === "manual" ? `MAN (${manualSubCount})` : tab}
                  </button>
                );
              })}
            </div>
          </div>
        )}

        <div className="flex-1 overflow-y-auto divide-y" style={{ borderColor: "var(--border-hairline)" }}>
          {filteredSubs.length === 0 ? (
            <EmptyColumn
              message={
                analysis.subtitleTracks.length === 0
                  ? "NO SUBTITLE TRACKS FOUND"
                  : "NO MATCHING LANGUAGES"
              }
            />
          ) : (
            filteredSubs.map((sub) => {
              const checked = selectedSubIds.has(sub.id);
              return (
                <button
                  key={sub.id}
                  type="button"
                  onClick={() => onToggleSub(sub.id)}
                  className="w-full text-left px-3.5 py-2 flex items-center gap-3 transition-colors cursor-pointer"
                  style={{
                    backgroundColor: checked
                      ? "var(--accent-soft)"
                      : "transparent",
                    borderColor: "var(--border-hairline)",
                  }}
                >
                  <SwissCheckbox checked={checked} />
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="text-xs font-medium truncate">
                        {sub.langName}
                      </span>
                      <span
                        className="font-mono-tabular text-[0.68rem] uppercase shrink-0"
                        style={{ color: "var(--text-muted)" }}
                      >
                        {sub.langCode}
                      </span>
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0">
                    <span
                      className="font-mono-tabular text-[0.68rem] px-1.5 py-0.5 border rounded-[2px] uppercase"
                      style={{
                        borderColor: "var(--border-hairline)",
                        backgroundColor: "var(--bg-surface)",
                        color: sub.isAuto
                          ? "var(--text-muted)"
                          : "var(--status-ok)",
                      }}
                    >
                      {sub.isAuto ? "AUTO" : "MANUAL"}
                    </span>
                    <span
                      className="font-mono-tabular text-[0.68rem] px-1.5 py-0.5 border rounded-[2px] uppercase"
                      style={{
                        borderColor: checked
                          ? "var(--accent)"
                          : "var(--border-hairline)",
                        backgroundColor: "var(--bg-surface)",
                        color: checked ? "var(--accent)" : "var(--text-primary)",
                      }}
                    >
                      .{sub.ext}
                    </span>
                  </div>
                </button>
              );
            })
          )}
        </div>
      </section>
    </div>
  );
}

function ColumnHeader({
  index,
  title,
  subtitle,
  totalCount,
  selectedCount,
  onClear,
}: {
  index: string;
  title: string;
  subtitle: string;
  totalCount: number;
  selectedCount: number;
  onClear: () => void;
}) {
  return (
    <div
      className="px-3.5 py-2.5 border-b flex items-center justify-between shrink-0 select-none"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: "var(--border-hairline)",
      }}
    >
      <div className="flex items-baseline gap-2 min-w-0">
        <span
          className="font-mono-tabular font-bold text-xs"
          style={{ color: "var(--accent)" }}
        >
          {index}
        </span>
        <span className="font-semibold text-xs tracking-[0.1em] uppercase">
          {title}
        </span>
        <span
          className="hidden lg:inline font-mono-tabular text-[0.68rem] truncate"
          style={{ color: "var(--text-muted)" }}
        >
          {subtitle}
        </span>
      </div>
      <div className="flex items-center gap-2 shrink-0">
        {selectedCount > 0 && (
          <button
            type="button"
            onClick={onClear}
            className="font-mono-tabular text-[0.68rem] uppercase px-1.5 py-0.5 border rounded-[2px] cursor-pointer hover:opacity-80"
            style={{
              borderColor: "var(--accent)",
              backgroundColor: "var(--accent)",
              color: "var(--accent-fg)",
            }}
            title="Clear selections in this column"
          >
            {selectedCount} SEL ×
          </button>
        )}
        <span
          className="font-mono-tabular text-[0.74rem]"
          style={{ color: "var(--text-muted)" }}
        >
          {String(totalCount).padStart(2, "0")}
        </span>
      </div>
    </div>
  );
}

function SwissCheckbox({ checked }: { checked: boolean }) {
  return (
    <span
      className="w-4 h-4 shrink-0 flex items-center justify-center border rounded-[1px] transition-colors"
      style={{
        borderColor: checked ? "var(--accent)" : "var(--border-strong)",
        backgroundColor: checked ? "var(--accent)" : "transparent",
        color: "var(--accent-fg)",
      }}
    >
      {checked && <Check className="w-3 h-3" strokeWidth={2.5} />}
    </span>
  );
}

function EmptyColumn({ message }: { message: string }) {
  return (
    <div
      className="h-32 flex items-center justify-center px-4 text-center font-mono-tabular text-[0.74rem] uppercase tracking-wider"
      style={{ color: "var(--text-muted)" }}
    >
      {message}
    </div>
  );
}
