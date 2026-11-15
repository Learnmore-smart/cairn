import { useEffect, useState } from "react";
import { api, type LicenseInfo } from "../api";
import { Section } from "../components/Section";
import { t } from "../i18n";

const PRO_URL = "https://cairn.supastack.dev/?welcome=pro";

/** Pro activation — paste the `CAIRN1.*` key emailed after purchase. */
export function LicenseSection() {
  const [lic, setLic] = useState<LicenseInfo | null | "loading">("loading");
  const [key, setKey] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api
      .licenseStatus()
      .then(setLic)
      .catch(() => setLic(null));
  }, []);

  const activate = async () => {
    const k = key.trim();
    if (!k) return;
    setBusy(true);
    setErr(null);
    try {
      const info = await api.licenseActivate(k);
      setLic(info);
      setKey("");
      // Vault caps + timed-unlock UI flip on `app_caps` — tell the tab.
      window.dispatchEvent(new CustomEvent("cairn:license"));
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  if (lic === "loading") return null;

  if (lic) {
    return (
      <Section title={t("license.title")}>
        <p className="flex items-center gap-2 text-[12.5px] text-mut">
          <span className="inline-block h-2 w-2 rounded-full bg-good" />
          {t("license.active", { email: lic.email })}
        </p>
      </Section>
    );
  }

  return (
    <Section title={t("license.title")} hint={t("license.hint")}>
      <div className="flex gap-2">
        <input
          className="min-w-0 flex-1 rounded-md border border-edge bg-raise px-3 py-2 font-mono text-[12px] text-fg placeholder:text-mut/60"
          placeholder="CAIRN1.…"
          value={key}
          onChange={(e) => setKey(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && void activate()}
        />
        <button
          className="rounded-md bg-accent px-4 py-2 text-[13px] font-semibold text-ink disabled:opacity-40"
          disabled={!key.trim() || busy}
          onClick={() => void activate()}
        >
          {t("license.activate")}
        </button>
      </div>
      {err ? <p className="mt-1.5 text-[12px] text-bad">{err}</p> : null}
      <p className="mt-2 text-[11.5px] text-mut/80">
        {t("license.noKey")}{" "}
        <button
          className="text-accent hover:underline"
          onClick={() => void api.openUrl(PRO_URL).catch(() => {})}
        >
          {t("license.buy")}
        </button>
      </p>
    </Section>
  );
}
