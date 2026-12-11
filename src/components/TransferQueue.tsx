import {
  X,
  FolderOpen,
  ExternalLink,
  Trash2,
  Square,
  ChevronDown,
  ChevronUp,
  RotateCcw,
} from "lucide-react";
import type { DownloadTaskState } from "../types";
import { formatBytes } from "../lib/formatters";

interface TransferQueueProps {
  tasks: DownloadTaskState[];
  expanded: boolean;
  onToggleExpand: () => void;
  onCancelTask: (taskId: string) => void;
  onRetryTask: (taskId: string) => void;
  onCancelAll: () => void;
  onClearFinished: () => void;
  onOpenFile: (path: string) => void;
  onRevealFile: (path: string) => void;
}

export function TransferQueue({
  tasks,
  expanded,
  onToggleExpand,
  onCancelTask,
  onRetryTask,
  onCancelAll,
  onClearFinished,
  onOpenFile,
  onRevealFile,
}: TransferQueueProps) {
  if (tasks.length === 0) return null;

  const activeTasks = tasks.filter(
    (t) =>
      t.status === "queued" ||
      t.status === "downloading" ||
      t.status === "remuxing"
  );
  const completedCount = tasks.filter((t) => t.status === "completed").length;
  const finishedCount = tasks.filter(
    (t) =>
      t.status === "completed" ||
      t.status === "cancelled" ||
      t.status === "error"
  ).length;

  return (
    <section
      className="shrink-0 border-t flex flex-col"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: "var(--border-hairline)",
      }}
    >
      {/* Queue Header Bar */}
      <div
        className="h-9 px-4 flex items-center justify-between border-b select-none"
        style={{
          borderColor: expanded ? "var(--border-hairline)" : "transparent",
        }}
      >
        <button
          type="button"
          onClick={onToggleExpand}
          className="flex items-center gap-2.5 text-left cursor-pointer"
        >
          {expanded ? (
            <ChevronDown className="w-3.5 h-3.5" />
          ) : (
            <ChevronUp className="w-3.5 h-3.5" />
          )}
          <span className="font-semibold text-xs tracking-[0.1em] uppercase">
            TRANSFER QUEUE
          </span>
          <span
            className="font-mono-tabular text-[0.74rem]"
            style={{ color: "var(--text-secondary)" }}
          >
            {activeTasks.length > 0 && (
              <span style={{ color: "var(--accent)" }}>
                {activeTasks.length} ACTIVE ·{" "}
              </span>
            )}
            {completedCount}/{tasks.length} DONE
          </span>
        </button>

        <div className="flex items-center gap-1.5">
          {activeTasks.length > 0 && (
            <button
              type="button"
              onClick={onCancelAll}
              className="h-6 px-2 flex items-center gap-1 border rounded-[2px] font-mono-tabular text-[0.68rem] uppercase cursor-pointer hover:opacity-85"
              style={{
                borderColor: "var(--status-err)",
                color: "var(--status-err)",
                backgroundColor: "var(--bg-canvas)",
              }}
              title="Terminate all active process trees"
            >
              <Square className="w-2.5 h-2.5 fill-current" />
              <span>CANCEL ALL</span>
            </button>
          )}
          {finishedCount > 0 && (
            <button
              type="button"
              onClick={onClearFinished}
              className="h-6 px-2 flex items-center gap-1 border rounded-[2px] font-mono-tabular text-[0.68rem] uppercase cursor-pointer hover:opacity-85"
              style={{
                borderColor: "var(--border-hairline)",
                color: "var(--text-secondary)",
                backgroundColor: "var(--bg-canvas)",
              }}
            >
              <Trash2 className="w-3 h-3" />
              <span>CLEAR</span>
            </button>
          )}
        </div>
      </div>

      {/* Queue Task List */}
      {expanded && (
        <div
          className="max-h-56 overflow-y-auto divide-y"
          style={{
            backgroundColor: "var(--bg-canvas)",
            borderColor: "var(--border-hairline)",
          }}
        >
          {tasks.map((task) => {
            const isActive =
              task.status === "queued" ||
              task.status === "downloading" ||
              task.status === "remuxing";

            const statusColor =
              task.status === "completed"
                ? "var(--status-ok)"
                : task.status === "error"
                  ? "var(--status-err)"
                  : task.status === "cancelled"
                    ? "var(--text-muted)"
                    : "var(--accent)";

            const statusLabel =
              task.status === "remuxing"
                ? "REMUX -C COPY"
                : task.status.toUpperCase();

            return (
              <div
                key={task.taskId}
                className="px-4 py-2 flex flex-col gap-1.5"
                style={{ borderColor: "var(--border-hairline)" }}
              >
                <div className="flex items-center justify-between gap-3">
                  {/* Left: Title + Format + Policy */}
                  <div className="flex items-center gap-2 min-w-0 flex-1">
                    <span
                      className="font-mono-tabular text-[0.68rem] px-1.5 py-0.5 border rounded-[2px] uppercase shrink-0"
                      style={{
                        borderColor: "var(--border-hairline)",
                        backgroundColor: "var(--bg-surface)",
                        color: statusColor,
                      }}
                    >
                      {statusLabel}
                    </span>
                    <span className="text-xs font-medium truncate">
                      {task.title}
                    </span>
                    <span
                      className="font-mono-tabular text-[0.68rem] px-1.5 py-0.5 border rounded-[2px] uppercase shrink-0"
                      style={{
                        borderColor: "var(--border-hairline)",
                        color: "var(--text-secondary)",
                      }}
                    >
                      {task.label}
                    </span>
                    <span
                      className="hidden lg:inline font-mono-tabular text-[0.68rem] uppercase shrink-0"
                      style={{ color: "var(--text-muted)" }}
                    >
                      {task.policyTag}
                    </span>
                  </div>

                  {/* Right: Telemetry + Actions */}
                  <div className="flex items-center gap-3 shrink-0 font-mono-tabular text-[0.74rem]">
                    <span style={{ color: "var(--text-secondary)" }}>
                      {task.totalBytes
                        ? `${formatBytes(task.downloadedBytes)} / ${formatBytes(task.totalBytes)}`
                        : task.downloadedBytes > 0
                          ? formatBytes(task.downloadedBytes)
                          : "—"}
                    </span>
                    {isActive && (
                      <>
                        <span
                          className="w-20 text-right"
                          style={{ color: "var(--text-secondary)" }}
                        >
                          {task.speedText}
                        </span>
                        <span
                          className="w-12 text-right"
                          style={{ color: "var(--text-muted)" }}
                        >
                          {task.etaText}
                        </span>
                      </>
                    )}
                    <span
                      className="w-12 text-right font-semibold"
                      style={{ color: statusColor }}
                    >
                      {task.progress.toFixed(1)}%
                    </span>

                    {/* Action Buttons */}
                    <div className="flex items-center gap-1">
                      {isActive && (
                        <button
                          type="button"
                          onClick={() => onCancelTask(task.taskId)}
                          className="w-6 h-6 flex items-center justify-center border rounded-[2px] cursor-pointer hover:opacity-85"
                          style={{
                            borderColor: "var(--border-strong)",
                            color: "var(--status-err)",
                          }}
                          title="Cancel download (kill process tree)"
                        >
                          <X className="w-3.5 h-3.5" />
                        </button>
                      )}
                      {(task.status === "error" ||
                        task.status === "cancelled") &&
                        task.canRetry && (
                          <button
                            type="button"
                            onClick={() => onRetryTask(task.taskId)}
                            className="w-6 h-6 flex items-center justify-center border rounded-[2px] cursor-pointer hover:opacity-85"
                            style={{
                              borderColor: "var(--accent)",
                              color: "var(--accent)",
                            }}
                            title="Retry download"
                          >
                            <RotateCcw className="w-3 h-3" />
                          </button>
                        )}
                      {task.status === "completed" && task.outputPath && (
                        <>
                          <button
                            type="button"
                            onClick={() => onOpenFile(task.outputPath!)}
                            className="w-6 h-6 flex items-center justify-center border rounded-[2px] cursor-pointer hover:opacity-85"
                            style={{
                              borderColor: "var(--border-hairline)",
                              color: "var(--text-primary)",
                            }}
                            title="Open downloaded file"
                          >
                            <ExternalLink className="w-3 h-3" />
                          </button>
                          <button
                            type="button"
                            onClick={() => onRevealFile(task.outputPath!)}
                            className="w-6 h-6 flex items-center justify-center border rounded-[2px] cursor-pointer hover:opacity-85"
                            style={{
                              borderColor: "var(--border-hairline)",
                              color: "var(--text-secondary)",
                            }}
                            title="Show in Explorer"
                          >
                            <FolderOpen className="w-3 h-3" />
                          </button>
                        </>
                      )}
                    </div>
                  </div>
                </div>

                {/* Swiss 2px Precision Progress Track */}
                <div
                  className="h-[2px] w-full overflow-hidden"
                  style={{ backgroundColor: "var(--border-hairline)" }}
                >
                  <div
                    className={`h-full transition-all duration-150 ${
                      task.status === "remuxing" ? "animate-swiss-pulse" : ""
                    }`}
                    style={{
                      width: `${Math.min(100, Math.max(0, task.progress))}%`,
                      backgroundColor: statusColor,
                    }}
                  />
                </div>

                {task.error && (
                  <div
                    className="font-mono-tabular text-[0.74rem] break-all"
                    style={{ color: "var(--status-err)" }}
                  >
                    ERR: {task.error}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
