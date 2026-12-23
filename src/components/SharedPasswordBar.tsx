import { Eye, EyeOff, KeyRound } from "lucide-react";
import { useState } from "react";

interface SharedPasswordBarProps {
  lockedCount: number;
  onTrySharedPassword: (password: string) => Promise<void> | void;
  isBatchRunning: boolean;
}

export function SharedPasswordBar({
  lockedCount,
  onTrySharedPassword,
  isBatchRunning,
}: SharedPasswordBarProps) {
  const [password, setPassword] = useState("");
  const [show, setShow] = useState(false);

  if (lockedCount < 2) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!password || isBatchRunning) return;
    await onTrySharedPassword(password);
    setPassword("");
  };

  return (
    <form
      onSubmit={handleSubmit}
      className="flex flex-wrap items-center justify-between gap-2 border-b px-4 py-2 shrink-0"
      style={{
        backgroundColor: "var(--surface-panel)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div className="flex items-center gap-2 text-[12px]">
        <KeyRound className="h-3.5 w-3.5" style={{ color: "var(--status-warning)" }} />
        <span className="font-medium">
          Shared password ({lockedCount} locked):
        </span>
      </div>

      <div className="flex items-center gap-2">
        <div className="relative">
          <input
            type={show ? "text" : "password"}
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            placeholder="Try one password on all locked..."
            className="w-56 rounded-md border py-1 pl-2.5 pr-7 text-[12px] outline-none"
            style={{
              borderColor: "var(--border-strong)",
              backgroundColor: "var(--surface-bg)",
              color: "var(--text-primary)",
            }}
          />
          <button
            type="button"
            onClick={() => setShow((s) => !s)}
            aria-label={show ? "Hide shared password" : "Show shared password"}
            className="absolute right-2 top-1/2 -translate-y-1/2 cursor-pointer"
            style={{ color: "var(--text-dim)" }}
          >
            {show ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
          </button>
        </div>
        <button
          type="submit"
          disabled={!password || isBatchRunning}
          className="rounded-md px-3 py-1 text-[12px] font-semibold cursor-pointer disabled:opacity-50"
          style={{
            backgroundColor: "var(--accent-primary)",
            color: "var(--accent-primary-fg)",
          }}
        >
          Try on All Locked
        </button>
      </div>
    </form>
  );
}
