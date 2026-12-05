import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage } from "./api";
import type { FolderPage, Session, SortState } from "../types";

/** Rows fetched per request; more are appended while scrolling. */
export const PAGE_SIZE = 200;

/** One folder's subfolders and files, paged, for the file list. */
export function useFolderListing(session: Session | null, folder: string, query: string, sort: SortState) {
  const [page, setPage] = useState<FolderPage | null>(null);
  const [loading, setLoading] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const generation = useRef(0);
  const inFlight = useRef(false);
  const shown = useRef(session);

  useEffect(() => {
    const current = ++generation.current;
    if (shown.current !== session) {
      shown.current = session;
      setPage(null);
    }
    inFlight.current = false;
    setLoadingMore(false);
    if (!session) {
      setPage(null);
      setLoading(false);
      return;
    }
    setLoading(true);
    setError(null);
    api
      .listFolder(session, folder, query, 0, PAGE_SIZE, sort)
      .then((result) => {
        if (current === generation.current) setPage(result);
      })
      .catch((e) => {
        if (current !== generation.current) return;
        setPage({ folders: [], items: [], filtered: 0 });
        setError(errorMessage(e));
      })
      .finally(() => {
        if (current === generation.current) setLoading(false);
      });
  }, [session, folder, query, sort]);

  const loadMore = useCallback(() => {
    if (!session || !page || loading || inFlight.current || page.items.length >= page.filtered) return;
    const current = generation.current;
    inFlight.current = true;
    setLoadingMore(true);
    api
      .listFolder(session, folder, query, page.items.length, PAGE_SIZE, sort)
      .then((result) => {
        if (current !== generation.current) return;
        setError(null);
        setPage((before) => (before ? { ...before, items: [...before.items, ...result.items] } : result));
      })
      .catch((e) => {
        if (current === generation.current) setError(errorMessage(e));
      })
      .finally(() => {
        if (current === generation.current) {
          inFlight.current = false;
          setLoadingMore(false);
        }
      });
  }, [session, page, loading, folder, query, sort]);

  return { page: shown.current === session ? page : null, loading, loadingMore, loadMore, error };
}
