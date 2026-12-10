// Chat → Artifacts: every artifact the chats made (documents, pages, code, images, tables), in one
// place, filtered by kind and searchable. Opening one goes to its chat with the artifact open.
import { useEffect, useState } from "react";
import { Search, Shapes, X } from "../components/icons";
import { artifactIcon, useKindLabel } from "../components/chat/ArtifactPanel";
import { call, type IndexedArtifact, type Project } from "../lib/api";
import { groupOf } from "../lib/artifacts";
import { useT } from "../lib/i18n";
import { timeAgo } from "../components/ui";

const FILTERS: [string, string][] = [
  ["all", "Todos"],
  ["doc", "Documentos"],
  ["web", "Páginas"],
  ["code", "Código"],
  ["image", "Imágenes y diagramas"],
  ["data", "Tablas"],
];

export function ArtifactsLibrary({ projects, tick, onOpen }: { projects: Project[]; tick: number; onOpen: (chat: string, id: string) => void }) {
  const t = useT();
  const kind = useKindLabel();
  const [items, setItems] = useState<IndexedArtifact[] | null>(null);
  const [filter, setFilter] = useState("all");
  const [q, setQ] = useState("");
  useEffect(() => {
    call<IndexedArtifact[]>("artifacts_index")
      .then(setItems)
      .catch(() => setItems([]));
  }, [tick]);
  const query = q.trim().toLowerCase();
  const shown = (items ?? []).filter((a) => (filter === "all" || groupOf(a.kind) === filter) && (!query || `${a.title} ${a.chat_title} ${a.preview} ${a.language}`.toLowerCase().includes(query)));
  const counts = (f: string) => (items ?? []).filter((a) => f === "all" || groupOf(a.kind) === f).length;
  const projectName = (id: string) => projects.find((p) => p.id === id)?.name;
  return (
    <div className="arts-home">
      <div className="page-head">
        <div>
          <h1>{t("Artefactos")}</h1>
          <p>{t("Todo lo que crearon tus chats: documentos, páginas, código, diagramas y tablas. Abrí uno para verlo, editarlo con el modelo o descargarlo.")}</p>
        </div>
      </div>
      <div className="arts-bar">
        <div className="seg sm arts-filters" role="tablist">
          {FILTERS.filter(([id]) => id === "all" || id === filter || counts(id) > 0).map(([id, label]) => (
            <button key={id} role="tab" aria-selected={filter === id} className={filter === id ? "on" : ""} onClick={() => setFilter(id)}>
              {t(label)} <span className="count">{counts(id)}</span>
            </button>
          ))}
        </div>
        <label className="chat-search arts-search">
          <Search />
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder={t("Buscar artefactos")} aria-label={t("Buscar artefactos")} />
          {q && (
            <button onClick={() => setQ("")} aria-label={t("Borrar")}>
              <X size={12} />
            </button>
          )}
        </label>
      </div>
      {items === null ? (
        <div className="muted small">{t("Buscando…")}</div>
      ) : shown.length === 0 ? (
        <div className="card card-pad empty-project">
          <Shapes size={28} />
          <b>{items.length ? t("Nada coincide.") : t("Todavía no hay artefactos")}</b>
          {!items.length && <p className="small muted">{t("Pedile al chat un documento, un resumen para estudiar, una página interactiva, código o un diagrama: aparece acá y en el panel de su chat.")}</p>}
        </div>
      ) : (
        <div className="arts-grid">
          {shown.map((a) => {
            const I = artifactIcon(a.kind);
            const proj = a.project ? projectName(a.project) : "";
            return (
              <button key={`${a.chat}:${a.id}`} className="card art-card" onClick={() => onOpen(a.chat, a.id)}>
                <span className="art-card-top">
                  <span className="artifact-ic">
                    <I />
                  </span>
                  <span className="artifact-txt">
                    <b>{a.title || a.id}</b>
                    <span>
                      {kind(a.kind, a.language)}
                      {a.versions > 1 ? ` · v${a.versions}` : ""}
                    </span>
                  </span>
                </span>
                {a.preview && <span className="small muted clamp-2">{a.preview}</span>}
                <span className="tiny muted ellipsis">
                  {a.chat_title || t("Sin título")}
                  {proj ? ` · ${proj}` : ""} · {timeAgo(a.updated)}
                </span>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
