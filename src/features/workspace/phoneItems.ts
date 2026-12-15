import { useEffect, useState } from "react";
import { listCompanionItems, type CompanionSharedItem } from "../../lib/tauri";
import type { RoomItem } from "../../lib/types";

/** How often the Inbox asks again for what phones sent. */
const PHONE_ITEMS_REFRESH_MS = 3000;

/** What a phone sent, shown as a received item. */
export function phoneItemAsRoomItem(item: CompanionSharedItem): RoomItem {
  const text = item.kind === "text";
  return {
    id: `companion:${item.itemId}`,
    room_id: `companion:${item.phoneHostRef}`,
    direction: "incoming",
    item_kind: text ? "text" : "incoming_file",
    payload_type: text ? "text" : "file",
    display_name: item.name,
    mime_type: item.mimeType,
    size_bytes: item.size,
    created_at: item.createdAt,
    status: "received",
    text: item.text,
    saved_path: item.path,
  };
}

/** Text and files your phones sent this computer. */
export function usePhoneItems(): CompanionSharedItem[] {
  const [items, setItems] = useState<CompanionSharedItem[]>([]);
  useEffect(() => {
    let live = true;
    const load = () => void listCompanionItems()
      .then((next) => { if (live) setItems(next.filter((item) => item.direction === "from_phone")); })
      .catch(() => undefined);
    load();
    const timer = window.setInterval(load, PHONE_ITEMS_REFRESH_MS);
    return () => { live = false; window.clearInterval(timer); };
  }, []);
  return items;
}
