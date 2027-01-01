"""Drive the original date, chat, reader and media demos through their own windows."""
import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import re
import struct
import time
import wave

from test_aace_demo_window import DemoWindow, check, write_json
from test_aace_series_window import TimerWindow, submit


class CalendarWindow(TimerWindow):
    tick = "date_picker_Tick"


class ChatWindow(TimerWindow):
    tick = "ClockTick"


class VideoWindow(DemoWindow):
    def extra_env(self):
        from aace_video_probe import video_env
        return video_env(self.out)


def _write_wav(path, freq, secs=4.0, sr=22050):
    n = int(sr * secs)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(sr)
        frames = bytearray()
        for i in range(n):
            frames += struct.pack("<h", int(12000 * math.sin(2 * math.pi * freq * i / sr)))
        w.writeframes(bytes(frames))


class MusicWindow(TimerWindow):
    tick = "transport_controls_Tick"
    background = ("transport_controls_Tick", "media_player_Report")
    missing_root = False

    def verify(self, event, arg=None, **expected):
        while True:
            self.remaining()
            rows = self.trace.read_bytes().split(b"\n")[:-1] if self.trace.exists() else []
            if len(rows) <= len(self.steps):
                time.sleep(0.01)
                continue
            nxt = json.loads(rows[len(self.steps)])["event"]
            if event == nxt or nxt not in self.background:
                break
            DemoWindow.verify(self, nxt, json.loads(rows[len(self.steps)])["arg"])
        DemoWindow.verify(self, event, arg, **expected)

    def check_events(self):
        for line in self.trace.read_bytes().split(b"\n")[len(self.steps):-1]:
            row = json.loads(line)
            check(row["pid"] == self.process.pid and row["event"] in self.background,
                  f"unexpected event {row['event']}")

    def wait_state(self, predicate, message, timeout=3.5):
        end = time.monotonic() + min(timeout, self.remaining())
        while time.monotonic() < end:
            self.remaining()
            rows = self.trace.read_bytes().split(b"\n")[:-1] if self.trace.exists() else []
            while len(rows) > len(self.steps):
                nxt = json.loads(rows[len(self.steps)])
                if nxt["event"] not in self.background:
                    break
                DemoWindow.verify(self, nxt["event"], nxt["arg"])
                if predicate(self.last):
                    return self.last
            if self.last and predicate(self.last):
                return self.last
            time.sleep(0.02)
        raise AssertionError(message)

    def extra_env(self):
        from aace_video_probe import _library
        lib = _library(None)
        if self.missing_root:
            media_dir = self.out / "nonexistent-media-root"
        else:
            media_dir = self.out / "media"
            media_dir.mkdir(parents=True, exist_ok=True)
            tracks = [
                ("Alice - Sunrise.wav", 440.0),
                ("Bob - Moonlight.wav", 523.25),
                ("Carol - Ocean.wav", 659.25),
            ]
            for name, freq in tracks:
                p = media_dir / name
                if not p.exists():
                    _write_wav(p, freq)
        return {
            "AUTO_MEDIA_ROOT": str(media_dir),
            "AUTO_MPV_LIB": str(lib),
        }


def calendar(ui):
    ui.verify("Init", calendar_store_selected_date="2026-06-17", revision=0)
    ui.capture("june", "2026年6月", "Selected: 2026-06-17")
    ui.button("下一月", "date_picker_NextMonth", date_picker_view_month=7)
    ui.button("上一月", "date_picker_PrevMonth", date_picker_view_month=6)
    ui.button("21", "date_picker_PickDay", "2026-06-21", date_picker_draft="2026-06-21")
    ui.button("应用", "date_picker_Apply", calendar_store_selected_date="2026-06-21", revision=1)
    ui.capture("picked", "Selected: 2026-06-21")
    ui.type("YYYY-MM-DD", "2026-02-29", "date_picker_Edit", "date_picker_draft")
    submit(ui, "YYYY-MM-DD", "date_picker_Apply", revision=1,
           calendar_store_selected_date="2026-06-21", date_picker_input_err="请输入有效日期（YYYY-MM-DD）")
    ui.type("YYYY-MM-DD", "2028-02-29", "date_picker_Edit", "date_picker_draft")
    submit(ui, "YYYY-MM-DD", "date_picker_Apply", calendar_store_selected_date="2028-02-29",
           revision=2)
    ui.capture("leap", "Selected: 2028-02-29")
    ui.button("Today", "Today", calendar_store_selected_date="2026-06-17")
    ui.button("⚙ Settings", "ToggleSettings", calendar_store_show_settings=True)
    ui.button("🌙 Dark", "SetTheme", "dark", dark_mode=True)
    ui.capture("settings", "☀ Light")


def press(ui, pattern, event, arg=None, **expected):
    buttons = re.findall(r'button #(vnode_\d+) "([^"]*)"', ui.snapshot())
    ids = [i for i, label in buttons if re.search(pattern, label)]
    check(len(ids) == 1, f"{len(ids)} matches for {pattern}")
    ui.call("action", element_id=ids[0], action="press")
    ui.verify(event, arg, **expected)


def chat(ui):
    ui.verify("Init", chat_store_active_contact_id="alice", chat_store_loading=False)
    count = len(ui.last["chat_store_messages"])
    ui.capture("start", "Alice", "Bob", "AutoBot")
    ui.type("Search chats...", "Bob", "chat_sidebar_Input_local_query", "chat_store_search_query")
    press(ui, r"Bob 9:30", "chat_sidebar_SelectContact", "bob", chat_store_active_contact_id="bob")
    ui.type("Type a message...", "消息测试", "composer_Input_draft", "composer_draft")
    ui.button("😀", "composer_InsertEmoji", "😀", composer_draft="消息测试😀")
    ui.button("Send", "composer_DoSend", composer_draft="")
    rows = ui.last["chat_store_messages"]
    check(len(rows) == count + 1 and rows[-1]["text"] == "消息测试😀" and rows[-1]["mine"],
          "missing appended message")
    ui.button("🤖 Bot Reply", "message_thread_RequestBotReply")
    reply = ui.last["chat_store_messages"][-1]
    check(reply["sender"] == "Bob" and not reply["mine"] and "Sounds great" in reply["text"],
          "wrong simulated contact reply")
    ui.capture("reply", "消息测试😀", "Sounds great")
    ui.verify("ClockTick")
    check(ui.last["clock_secs"] >= 1, "inactive timer")

def reader(ui):
    ui.verify("Init", book_store_loading=False)
    ui.capture("shelf", "The Silent Garden", "Rivers of Time")
    ui.button("Settings", "__Navigate", "/settings")
    ui.button("A  Large", "pages_settings_SetFont", "large", pages_settings_font_size="large")
    ui.button("Compact", "pages_settings_SetLineHeight", "compact",
              pages_settings_line_height="compact")
    ui.button("Library", "__Navigate", "/")
    press(ui, "The Silent Garden", "pages_bookshelf_OpenBook", 1,
          pages_book_detail_book_id=1, pages_book_detail_has_book=True)
    ui.capture("detail", "Chapters", "The Silent Garden")
    chapter = ui.last["pages_book_detail_chapters"][0]
    press(ui, re.escape(chapter["title"]), "pages_book_detail_OpenChapter", 1,
          pages_reading_book_id=1, pages_reading_chapter_num=1,
          pages_reading_font_size="large", pages_reading_line_height="compact")
    first = ui.last["pages_reading_chapter"]
    check(first["title"] == chapter["title"] and len(first["body"]) > 100, "missing chapter text")
    ui.capture("first", first["title"], first["body"][:20])
    ui.button("Next →", "pages_reading_NextChapter", pages_reading_chapter_num=2)
    second = ui.last["pages_reading_chapter"]
    check(second["number"] == 2 and first["body"] != second["body"], "stale chapter")
    check(ui.last["pages_reading_progress_pct"] == 200 // ui.last["pages_reading_chapter_count"],
          "wrong progress")
    ui.button("☰ Contents", "pages_reading_ToggleToc", pages_reading_show_toc=True)
    ui.capture("contents", first["title"], second["title"])
    ui.button("← Prev", "pages_reading_PrevChapter", pages_reading_chapter_num=1)
    check(ui.last["book_store_books"][0]["progress"] == 33, "progress missing from store")
    ui.button("Library", "__Navigate", "/")
    ui.button("＋ Add Book", "pages_bookshelf_ShowAdd", pages_bookshelf_show_add=True)
    ui.type("Book title", "测试书目", "pages_bookshelf_Input_new_title", "pages_bookshelf_new_title")
    ui.type("Author", "读者", "pages_bookshelf_Input_new_author", "pages_bookshelf_new_author")
    ui.button("Add", "pages_bookshelf_SubmitAdd", pages_bookshelf_show_add=False)
    ui.capture("added", "测试书目", "读者")

def video(ui):
    from aace_video_probe import wait_video
    title = "Learn Rust & AutoLang in 10 Minutes"
    ui.verify("Init", video_store_loading=False)
    ui.capture("home", title, "Tech", "All")
    ui.button("Tech", "pages_home_SelectCategory", "Tech", video_store_active_category="Tech")
    check(all(row["category"] == "Tech" for row in ui.last["video_store_videos"]), "category leak")
    ui.type("Search videos, creators, topics...", "Rust", "pages_home_SearchInput", "pages_home_search_text")
    check([v["id"] for v in ui.last["video_store_videos"]] == [1], "wrong video search results")
    press(ui, re.escape(title), "pages_home_OpenVideo", 1, pages_watch_video_id=1,
          pages_watch_loaded=True)
    clip = ui.last["pages_watch_video"]
    check(clip["views"] == 856001 and clip["title"] == title, "wrong loaded movie")
    playback = wait_video(ui.out, min(3.5, ui.remaining()))
    write_json(ui.out / "playback.json", playback)
    ui.capture("watch", "Related Videos", title)
    ui.button("❤️ 42000", "pages_watch_ToggleLike")
    check(ui.last["pages_watch_video"]["likes"] == 42001, "like not saved")
    ui.button("← Back to Home", "pages_watch_GoHome")
    ui.capture("home-again", title)

def music(ui):
    ui.verify("Init", player_store_item_count=3, player_store_has_current=True,
              player_store_current_title="Sunrise", player_store_current_artist="Alice",
              player_store_is_playing=True)
    # Wait for real libmpv audio decoding and playback advancement.
    st = ui.wait_state(
        lambda s: s.get("media_player_actualState") == "playing"
        and s.get("player_store_duration", 0) >= 3.5
        and s.get("player_store_current_time", 0) >= 0.12,
        "libmpv did not advance audio playback",
    )
    check(st["player_store_duration_str"] in ("00:04", "00.0:04.0"),
          f"wrong duration_str {st['player_store_duration_str']!r}")
    binding = st["transport_controls_actionBinding"]
    # Pause via TransportControls button and verify libmpv holds paused state.
    btns = re.findall(r'button #(vnode_\d+) "暂停"', ui.snapshot())
    check(len(btns) == 2, f"expected Stage + TransportControls 暂停 buttons, got {len(btns)}")
    ui.call("action", element_id=btns[0], action="press")
    ui.verify("stage_PlayPause", player_store_is_playing=False)
    paused_st = ui.wait_state(
        lambda s: s.get("media_player_actualState") == "paused",
        "libmpv did not report paused state",
    )
    paused_at = paused_st["player_store_current_time"]
    # Seek via TransportControls input + commit.
    element, _ = ui.inputs()["定位秒数"]
    ui.call("action", element_id=element, action="type_text", value="1.5")
    ui.verify("transport_controls_EditTime", [binding, "1.5"], transport_controls_timeInput="1.5")
    ui.button("定位", "transport_controls_CommitTime", binding,
              player_store_seek_target=1.5, player_store_seek_revision=1)
    seek_st = ui.wait_state(
        lambda s: abs(s.get("player_store_current_time", 0) - 1.5) < 0.4,
        "libmpv did not report seeked position near 1.5s",
    )
    check(seek_st["player_store_current_time"] > paused_at or abs(seek_st["player_store_current_time"] - 1.5) < 0.4,
          "seek position mismatch")
    # Volume, mute, rate via TransportControls.
    ui.button("提高音量", "transport_controls_Volume", [binding, "up"], player_store_volume=95)
    ui.wait_state(lambda s: s.get("media_player_actualVolume") == 95, "mpv did not confirm volume=95")
    ui.button("静音", "transport_controls_Mute", binding, player_store_is_muted=True)
    ui.wait_state(lambda s: s.get("media_player_actualMute") is True, "mpv did not confirm mute=true")
    ui.button("取消静音", "transport_controls_Mute", binding, player_store_is_muted=False)
    ui.wait_state(lambda s: s.get("media_player_actualMute") is False, "mpv did not confirm mute=false")
    ui.button("1.5×", "transport_controls_Rate", [binding, 15], player_store_playback_rate=1.5)
    ui.wait_state(lambda s: s.get("media_player_actualRate") == 1.5, "mpv did not confirm rate=1.5")
    # Next/Prev/Like/Repeat/Queue/ViewMode/DarkMode.
    ui.button("下一首", "NextTrack", player_store_current_title="Moonlight",
              player_store_current_artist="Bob", player_store_is_playing=True)
    ui.button("上一首", "PrevTrack", player_store_current_title="Sunrise",
              player_store_current_artist="Alice")
    ui.button("收藏", "ToggleLike", player_store_is_current_liked=True)
    ui.button("顺序播放", "CycleRepeat", player_store_repeat_mode="shuffle")
    ui.button("播放队列", "ToggleQueue", player_store_show_queue=True)
    press(ui, r"Ocean Carol", "queue_drawer_SelectIndex", 2,
          player_store_current_title="Ocean", player_store_current_artist="Carol")
    ui.button("切换视图", "ToggleView", player_store_view_mode="tracklist")
    ui.button("深浅主题", "nav_sidebar_SwitchTheme", dark_mode=False)
    # Wait for TransportControls Tick to bind new track Ocean, then pause via TransportControls.
    ocean_st = ui.wait_state(
        lambda s: s.get("media_player_actualState") == "playing"
        and s.get("transport_controls_boundResourceId") == s.get("player_store_current_id"),
        "TransportControls did not rebind to Ocean",
    )
    ocean_binding = ocean_st["transport_controls_actionBinding"]
    ui.button("暂停", "transport_controls_Play", [ocean_binding, "pause"], player_store_is_playing=False)
    ui.wait_state(lambda s: s.get("media_player_actualState") == "paused", "pause before capture failed")
    ui.capture("tracklist", "Ocean", "Carol", "Alice", "Bob")


def music_missing_root(ui):
    ui.verify("Init", player_store_item_count=0, player_store_root_missing=True,
              player_store_has_current=False)
    ui.button("切换视图", "ToggleView", player_store_view_mode="tracklist")
    ui.capture("missing", "音乐目录不存在")


def blog(ui):
    ui.verify("Init", blog_store_loading=False, blog_store_category="All")
    check(len(ui.last["blog_store_articles"]) == 6, "expected 6 seeded articles")
    ui.capture("home", "Stories & Ideas", "Getting Started with Rust")
    ui.button("Rust", "pages_home_TagChanged", "Rust", blog_store_category="Rust")
    check(all(a["category"] == "Rust" for a in ui.last["blog_store_articles"])
          and len(ui.last["blog_store_articles"]) == 2, "wrong Rust filter")
    ui.button("All", "pages_home_TagChanged", "All", blog_store_category="All")
    press(ui, "Getting Started with Rust", "pages_home_OpenPost", 6,
          pages_detail_post_id=6, pages_detail_loaded=True)
    check(len(ui.last["pages_detail_paragraphs"]) == 3, "expected 3 split paragraphs")
    ui.capture("detail", "Getting Started with Rust", "12 claps")
    press(ui, r"12 claps", "pages_detail_Clap")
    check(ui.last["pages_detail_article"]["claps"] == 13, "clap did not increment")
    press(ui, r"13 claps", "pages_detail_Clap")
    check(ui.last["pages_detail_article"]["claps"] == 12, "clap did not toggle off")
    press(ui, r"12 claps", "pages_detail_Clap")
    check(ui.last["pages_detail_article"]["claps"] == 13, "clap did not re-increment")
    ui.button("← Back to Stories", "pages_detail_Back")
    ui.button("Write", "WritePost")
    # Failed submit keeps draft intact and displays validation error.
    ui.button("Publish", "pages_editor_PublishClicked", pages_editor_show_error=True,
              pages_editor_error_message="Title cannot be empty")
    ui.type("Title of your story...", "Spark ARM64 Blog", "pages_editor_Input_title", "pages_editor_title")
    check(ui.last["pages_editor_show_error"] is False, "title error not cleared")
    ui.button("Publish", "pages_editor_PublishClicked", pages_editor_show_error=True,
              pages_editor_error_message="Content cannot be empty", pages_editor_title="Spark ARM64 Blog")
    ui.button("AutoUI", "pages_editor_SelectCategory", "AutoUI", pages_editor_category="AutoUI")
    ui.type("Your name (e.g. Jane Doe)", "ZPM", "pages_editor_Input_author", "pages_editor_author")
    ui.type("Brief subtitle or lead summary...", "Three-path check",
            "pages_editor_Input_summary", "pages_editor_summary")
    body_el, _ = ui.inputs()["Write your story here... Separate paragraphs with blank lines."]
    body_text = "First paragraph.\n\nSecond paragraph."
    ui.call("action", element_id=body_el, action="type_text", value=body_text)
    ui.verify("pages_editor_Input_body", body_text, pages_editor_body=body_text)
    ui.button("Publish", "pages_editor_PublishClicked")
    check(len(ui.last["blog_store_articles"]) == 7
          and ui.last["blog_store_articles"][0]["title"] == "Spark ARM64 Blog", "missing published post")
    ui.capture("published", "Spark ARM64 Blog", "7 articles")
    press(ui, "High Performance WASI", "pages_home_OpenPost", 1, pages_detail_post_id=1)
    ui.button("🗑️ Delete", "pages_detail_AskDelete", pages_detail_show_delete_confirm=True)
    ui.button("Cancel", "pages_detail_CancelDelete", pages_detail_show_delete_confirm=False)
    ui.button("🗑️ Delete", "pages_detail_AskDelete", pages_detail_show_delete_confirm=True)
    ui.button("Yes, Delete", "pages_detail_ConfirmDelete")
    check(len(ui.last["blog_store_articles"]) == 6
          and all(a["id"] != 1 for a in ui.last["blog_store_articles"]), "deleted post still present")


def blog_reopened(ui):
    ui.verify("Init", blog_store_loading=False)
    by_id = {a["id"]: a for a in ui.last["blog_store_articles"]}
    check(7 in by_id and by_id[7]["title"] == "Spark ARM64 Blog" and 1 not in by_id
          and by_id[6]["claps"] == 13, "blog persistence mismatch")
    ui.capture("restored", "Spark ARM64 Blog")


def kanban(ui):
    ui.verify("Init", board_store_loading=False)
    initial_count = len(ui.last["board_store_cards"])
    check(initial_count >= 3, f"expected seeded kanban cards, got {initial_count}")
    ui.capture("board", "Project Board", "To Do", "In Progress", "Done")
    # Add two duplicate-named cards to verify ID-based disambiguation on move/delete.
    ui.type("Add a card…", "Duplicate Task", "pages_board_Input_new_title", "pages_board_new_title")
    ui.button("+ Add Card", "pages_board_AddCard", pages_board_new_title="")
    ui.type("Add a card…", "Duplicate Task", "pages_board_Input_new_title", "pages_board_new_title")
    ui.button("+ Add Card", "pages_board_AddCard", pages_board_new_title="")
    dups = [c for c in ui.last["board_store_cards"] if c["title"] == "Duplicate Task"]
    check(len(dups) == 2 and dups[0]["id"] != dups[1]["id"]
          and all(c["column"] == "todo" for c in dups), "duplicate cards must have distinct ids")
    first_id, second_id = dups[0]["id"], dups[1]["id"]
    # Move only the first duplicate card todo -> doing -> done via the rendered ">" buttons.
    todo_moves = re.findall(r'button #(vnode_\d+) ">"', ui.snapshot())
    check(len(todo_moves) >= 2, "missing move buttons")
    # Locate the move button right next to the first Duplicate Task card in snapshot order.
    lines = ui.snapshot().splitlines()
    dup_move_ids = []
    dup_del_ids = []
    for idx, line in enumerate(lines):
        if 'text #' in line and '"Duplicate Task"' in line:
            window_lines = "\n".join(lines[idx:idx + 6])
            m = re.search(r'button #(vnode_\d+) ">"', window_lines)
            d = re.search(r'button #(vnode_\d+) "×"', window_lines)
            if m:
                dup_move_ids.append(m.group(1))
            if d:
                dup_del_ids.append(d.group(1))
    check(len(dup_move_ids) == 2 and len(dup_del_ids) == 2, "expected 2 duplicate card button pairs")
    ui.call("action", element_id=dup_move_ids[0], action="press")
    ui.verify("pages_board_MoveCard", [first_id, "doing"])
    by_id = {c["id"]: c for c in ui.last["board_store_cards"]}
    check(by_id[first_id]["column"] == "doing" and by_id[second_id]["column"] == "todo",
          "move affected wrong duplicate card")
    # Move first_id from doing -> done.
    lines = ui.snapshot().splitlines()
    doing_move = None
    for idx, line in enumerate(lines):
        if 'text #' in line and '"Duplicate Task"' in line:
            window_lines = "\n".join(lines[idx:idx + 6])
            m = re.search(r'button #(vnode_\d+) ">"', window_lines)
            if m:
                doing_move = m.group(1)
    check(doing_move is not None, "missing doing move button")
    ui.call("action", element_id=doing_move, action="press")
    ui.verify("pages_board_MoveCard", [first_id, "done"])
    by_id = {c["id"]: c for c in ui.last["board_store_cards"]}
    check(by_id[first_id]["column"] == "done" and by_id[second_id]["column"] == "todo",
          "second move failed")
    # Delete only the second duplicate card (still in To Do).
    lines = ui.snapshot().splitlines()
    todo_del = None
    for idx, line in enumerate(lines):
        if 'text #' in line and '"Duplicate Task"' in line:
            window_lines = "\n".join(lines[idx:idx + 6])
            if '">' in window_lines:
                m = re.search(r'button #(vnode_\d+) "×"', window_lines)
                if m:
                    todo_del = m.group(1)
                    break
    check(todo_del is not None, "missing todo delete button")
    ui.call("action", element_id=todo_del, action="press")
    ui.verify("pages_board_RemoveCard", second_id)
    by_id = {c["id"]: c for c in ui.last["board_store_cards"]}
    check(first_id in by_id and by_id[first_id]["column"] == "done" and second_id not in by_id,
          "delete removed wrong duplicate card")
    ui.button("🌙", "ToggleDarkMode", dark_mode=False)
    ui.capture("updated", "Duplicate Task")


def kanban_reopened(ui):
    ui.verify("Init", board_store_loading=False)
    dups = [c for c in ui.last["board_store_cards"] if c["title"] == "Duplicate Task"]
    check(len(dups) == 1 and dups[0]["column"] == "done", "kanban persistence mismatch")
    ui.capture("restored", "Duplicate Task")


def realworld(ui):
    ui.verify("Init", article_store_loading=False)
    check(ui.last["auth_store_me"]["id"] == 0, "expected logged-out initial state")
    seed_count = len(ui.last["article_store_articles"])
    check(seed_count >= 2, f"expected seeded realworld articles, got {seed_count}")
    ui.capture("home", "conduit", "Global Feed", "Popular Tags")
    ui.button("React", "pages_home_SetTag", "React", article_store_active_tag="React")
    ui.button("Global Feed", "pages_home_ClearTag", article_store_active_tag="")
    # Sign in: first verify wrong default password fails, then enter real credential.
    ui.button("Sign in", "__Navigate", "/login")
    btns = re.findall(r'button #(vnode_\d+) "Sign in"', ui.snapshot())
    check(len(btns) >= 2, f"expected nav + submit Sign in buttons, got {len(btns)}")
    ui.call("action", element_id=btns[-1], action="press")
    ui.verify("pages_login_Submit", pages_login_error="email or password is invalid")
    pw_el, _ = ui.inputs()["Password"]
    ui.call("action", element_id=pw_el, action="type_text", value="sarah-secret")
    ui.verify("pages_login_Input_password", None)
    check(ui.last["pages_login_password"] is None, "password leaked into trace")
    btns = re.findall(r'button #(vnode_\d+) "Sign in"', ui.snapshot())
    ui.call("action", element_id=btns[-1], action="press")
    ui.verify("pages_login_Submit")
    check(ui.last["auth_store_me"]["id"] != 0
          and ui.last["auth_store_me"]["username"] == "Sarah Chen"
          and ui.last["auth_store_me"]["token"] == "tok-1", "login failed")
    # Create article using cross-store AuthStore.me.token.
    ui.button("New Post", "__Navigate", "/editor/new", pages_editor_editing=False)
    ui.type("Article Title", "Spark RealWorld Post", "pages_editor_Input_title", "pages_editor_title")
    ui.type("url-slug (lowercase, dashes)", "spark-realworld-post",
            "pages_editor_Input_slug", "pages_editor_slug")
    ui.type("What's this article about?", "AACE multi-store demo",
            "pages_editor_Input_description", "pages_editor_description")
    body_el, _ = ui.inputs()["Write your article (markdown supported in stage 3)"]
    ui.call("action", element_id=body_el, action="type_text", value="Hello from Spark ARM64!")
    ui.verify("pages_editor_Input_body", "Hello from Spark ARM64!",
              pages_editor_body="Hello from Spark ARM64!")
    ui.type("Tags (comma-separated)", "AutoUI,Rust", "pages_editor_Input_tagList", "pages_editor_tagList")
    ui.button("Publish Article", "pages_editor_Publish")
    posts = {a["slug"]: a for a in ui.last["article_store_articles"]}
    check("spark-realworld-post" in posts and posts["spark-realworld-post"]["author"] == "Sarah Chen",
          "published article missing or wrong author")
    ui.capture("feed", "Spark RealWorld Post")
    # Open article detail, favorite, and post a comment.
    press(ui, "Spark RealWorld Post", "pages_home_OpenArticle", "spark-realworld-post",
          pages_article_detail_slug="spark-realworld-post")
    ui.button("♥ 0", "pages_article_detail_Favorite")
    check(ui.last["article_store_current_article"]["favoritesCount"] == 1, "favorite count mismatch")
    c_el, _ = ui.inputs()["Write a comment..."]
    ui.call("action", element_id=c_el, action="type_text", value="Awesome post!")
    ui.verify("pages_article_detail_Input_new_comment", "Awesome post!",
              pages_article_detail_new_comment="Awesome post!")
    ui.button("Post Comment", "pages_article_detail_SubmitComment", pages_article_detail_new_comment="")
    check(len(ui.last["article_store_comments"]) == 1
          and ui.last["article_store_comments"][0]["body"] == "Awesome post!", "comment missing")
    ui.capture("detail", "Spark RealWorld Post", "Awesome post!")
    # Profile & Follow.
    ui.button("Sarah Chen", "GoProfile", "Sarah Chen", pages_profile_username="Sarah Chen")
    check(ui.last["article_store_viewed_profile"]["username"] == "Sarah Chen", "profile load failed")
    ui.button("+ Follow", "pages_profile_Follow")
    check("Sarah Chen" in ui.last["article_store_following"], "follow state missing")
    # Settings & Logout.
    ui.button("Settings", "__Navigate", "/settings")
    ui.button("Or click here to logout.", "pages_settings_Logout")
    check(ui.last["auth_store_me"]["id"] == 0, "logout failed")


class ChartsWindow(TimerWindow):
    tick = "Tick"


class SysMonitorWindow(TimerWindow):
    tick = "Tick"


class DatabaseWindow(TimerWindow):
    tick = "data_table_view_Tick"


class LauncherWindow(TimerWindow):
    tick = "command_palette_Tick"


import os
import struct
import zlib


def _write_png(path, rgb, size=4):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    raw = b"".join(b"\x00" + bytes(rgb) * size for _ in range(size))
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


class ImageViewerWindow(MusicWindow):
    tick = "__TickAll"
    background = ("__TickAll", "SettleTick", "image_viewport_Tick")

    def extra_env(self):
        fixtures = self.out.parent.parent / "tests" / "fixtures"
        fixtures.mkdir(parents=True, exist_ok=True)
        for name, rgb in (("alpha-4x4.png", (60, 180, 120)), ("scenic-320x240.png", (80, 120, 220))):
            p = fixtures / name
            if not p.exists():
                _write_png(p, rgb, size=8)
        return {}


def image_viewer(ui):
    ui.verify("Init", view_state="empty", image_count=0)
    ui.capture("empty", "Image Viewer", "No images yet", "Open File", "Open Directory")
    # Open Directory -> SettleTick loads both PNG fixtures and enters ready view.
    ui.button("Open Directory", "OpenDirectory")
    st = ui.wait_state(
        lambda s: s.get("view_state") == "ready"
        and s.get("image_count") == 2
        and s.get("image_viewport_seen_src", "").endswith("alpha-4x4.png"),
        "031-image-viewer did not settle into ready state with 2 fixture PNGs",
    )
    check(st["selected_name"] == "alpha-4x4.png", f"unexpected first image: {st['selected_name']!r}")
    ui.capture("directory", "Image Viewer", "alpha-4x4.png", "scenic-320x240.png", "Ready")
    # Controlled ImageViewport transforms: 1:1, More -> RotateRight, Reset.
    ui.button("1:1", "image_viewport_OneToOne", fit_mode="one-to-one", status="视图已接受")
    ui.button("更多", "image_viewport_ToggleMore", image_viewport_more_open=True)
    ui.button("右转90°", "image_viewport_RotateRight", rotation=90, status="视图已接受")
    # Select second image from sidebar thumbnail list.
    ui.button("scenic-320x240.png", "SelectImage", 1, selected_index=1)
    ui.wait_state(
        lambda s: s.get("view_state") == "ready"
        and s.get("image_viewport_seen_src", "").endswith("scenic-320x240.png"),
        "SelectImage(1) did not load scenic-320x240.png",
    )
    # Refresh stats + toggle fullscreen + Open File.
    ui.button("Stats", "RefreshStats")
    check("img-sess-" in ui.last["stats"], f"missing session stats: {ui.last['stats']!r}")
    ui.button("Fullscreen", "ToggleFullscreen", is_fullscreen=True)
    ui.button("Open File", "OpenFile")
    ui.wait_state(
        lambda s: s.get("view_state") == "ready"
        and s.get("image_viewport_seen_src", "").endswith("scenic-320x240.png"),
        "OpenFile did not settle on scenic-320x240.png",
    )
    ui.capture("single-file", "Image Viewer", "Ready", "scenic-320x240.png")


class VideoPlayerWindow(MusicWindow):
    def extra_env(self):
        from aace_video_probe import _fixture, _library
        lib = _library(None)
        if self.missing_root:
            media_dir = self.out / "nonexistent-video-root"
        else:
            media_dir = self.out / "videos"
            (media_dir / "Demo").mkdir(parents=True, exist_ok=True)
            for rel in ("Demo/Alpha.mp4", "Demo/Beta.mp4"):
                p = media_dir / rel
                if not p.exists():
                    with p.open("wb") as out:
                        out.writelines(_fixture())
        return {
            "AUTO_MEDIA_ROOT": str(media_dir),
            "AUTO_MPV_LIB": str(lib),
        }


def video_player(ui):
    ui.verify("Init", player_store_item_count=2, player_store_has_current=True,
              player_store_current_title="Alpha", player_store_is_playing=True,
              player_store_show_playlist=True)
    # Wait for real libmpv video decoding and playback advancement.
    st = ui.wait_state(
        lambda s: s.get("media_player_actualState") == "playing"
        and s.get("player_store_duration", 0) >= 3.5
        and s.get("player_store_current_time", 0) >= 0.12,
        "libmpv did not advance 030 video playback",
    )
    check(st["player_store_duration_str"] in ("00:04", "00.0:04.0"),
          f"wrong duration_str {st['player_store_duration_str']!r}")
    ui.capture("playing", "Video Player", "Alpha", "播放队列")
    # Pause via TransportControls button and verify libmpv pauses.
    ui.button("暂停", "transport_controls_Play", [ui.last["transport_controls_actionBinding"], "pause"],
              player_store_is_playing=False)
    ui.wait_state(lambda s: s.get("media_player_actualState") == "paused", "libmpv did not pause")
    # Seek via TransportControls input + commit.
    element, _ = ui.inputs()["定位秒数"]
    ui.call("action", element_id=element, action="type_text", value="1.5")
    ui.verify("transport_controls_EditTime", [ui.last["transport_controls_actionBinding"], "1.5"],
              transport_controls_timeInput="1.5")
    ui.button("定位", "transport_controls_CommitTime", ui.last["transport_controls_actionBinding"],
              player_store_seek_target=1.5, player_store_seek_revision=1)
    ui.wait_state(lambda s: abs(s.get("player_store_current_time", 0) - 1.5) < 0.5,
                  "libmpv did not report seeked position near 1.5s")
    # Mute and rate via TransportControls.
    ui.button("静音", "transport_controls_Mute", ui.last["transport_controls_actionBinding"],
              player_store_is_muted=True)
    ui.wait_state(lambda s: s.get("media_player_actualMute") is True, "mpv did not confirm mute=true")
    ui.button("1.5×", "transport_controls_Rate", [ui.last["transport_controls_actionBinding"], 15],
              player_store_playback_rate=1.5)
    ui.wait_state(lambda s: s.get("media_player_actualRate") == 1.5, "mpv did not confirm rate=1.5")
    # Next / Previous video via app bar buttons.
    ui.button("下一部", "NextMedia", player_store_current_title="Beta", player_store_current_index=1)
    ui.button("上一部", "PreviousMedia", player_store_current_title="Alpha", player_store_current_index=0)
    ui.capture("controls", "Video Player", "Alpha", "播放队列")


def video_player_missing_root(ui):
    ui.verify("Init", player_store_root_missing=True, player_store_item_count=0,
              player_store_has_current=False)
    ui.capture("missing-root", "Video Player", "播放队列")


class PaintWindow(TimerWindow):
    tick = "color_picker_Tick"


def paint(ui):
    ui.verify("Init", tool="pencil", cur="#111827FF", saved="1", cur_rev=1,
              color_picker_d_hex="#111827FF")
    check(len(ui.last["px"]) == 256 and len(ui.last["cells_nodes"]) == 256,
          "expected 256 pixel cells and canvas nodes")
    ui.capture("initial", "Paint", "px42=#FFFFFFFF", "RGB/HSV", "Current")
    # Tool switching.
    ui.button("◻ Eraser", "SetTool", "eraser", tool="eraser")
    ui.button("🪣 Fill", "SetTool", "fill", tool="fill")
    ui.button("💧 Picker", "SetTool", "picker", tool="picker")
    ui.button("✏ Pencil", "SetTool", "pencil", tool="pencil")
    # ColorPicker HEX input + Enter commit -> PickCommitted -> cur updated.
    snap = ui.snapshot()
    inps = re.findall(r'input #(vnode_\d+)', snap)
    check(len(inps) >= 5, f"expected HEX + RGBA inputs, got {len(inps)}")
    hex_id, r_id = inps[0], inps[1]
    ui.call("action", element_id=hex_id, action="type_text", value="#EF4444FF")
    ui.verify("color_picker_HexInput", "#EF4444FF", color_picker_hex_text="#EF4444FF")
    ui.call("action", element_id=hex_id, action="submit")
    ui.verify("color_picker_HexEnter", cur="#EF4444FF", cur_rev=2, color_picker_d_hex="#EF4444FF")
    # ColorPicker RGB/HSV toggle + R channel edit & commit.
    ui.button("RGB/HSV", "color_picker_ToggleHsv", color_picker_hsv_mode=True)
    ui.button("RGB/HSV", "color_picker_ToggleHsv", color_picker_hsv_mode=False)
    ui.call("action", element_id=r_id, action="type_text", value="0")
    ui.verify("color_picker_RPreview", "0", color_picker_ch_r="0")
    ui.call("action", element_id=r_id, action="submit")
    ui.verify("color_picker_RCommitted", cur="#004444FF", cur_rev=3, color_picker_d_hex="#004444FF")
    ui.capture("color-picked", "Paint", "px42=#FFFFFFFF", "RGB/HSV")
    # Canvas hit test (if AURA exposes canvas press) or Fill/Save/New/Load/Undo/Redo.
    ui.button("Save", "Save", saved="1", status="saved")
    ui.button("New", "New", saved="0", status="new canvas")
    ui.button("Load", "Load", saved="1", status="loaded")
    ui.button("Undo", "Undo", saved="0")
    ui.button("Redo", "Redo", saved="0")
    ui.button("Save", "Save", saved="1", status="saved")
    ui.capture("saved", "Paint", "saved")


def paint_reopened(ui):
    ui.verify("Init", tool="pencil", cur="#111827FF", saved="1")
    ui.button("Load", "Load", saved="1", status="loaded")
    ui.capture("restored", "Paint", "loaded")


class MinesweeperWindow(TimerWindow):
    tick = "__TickAll"


def minesweeper(ui):
    ui.verify("Init", minesweeper_store_difficulty="beginner",
              minesweeper_store_rows=9, minesweeper_store_cols=9,
              minesweeper_store_mine_count=10, minesweeper_store_game_state="ready",
              minesweeper_store_mines_label="💣 10")
    check(len(ui.last["minesweeper_store_board"]) == 81, "expected 81 cells on beginner board")
    ui.capture("ready", "💣 10", "⏱ 0s", "初级 9×9")
    # Click center cell (4, 4) — guaranteed safe 3x3 zone, deterministic LCG flood-fill.
    cell_btns = re.findall(r'button #(vnode_\d+) "　"', ui.snapshot())
    check(len(cell_btns) == 81, f"expected 81 unrevealed cell buttons, got {len(cell_btns)}")
    ui.call("action", element_id=cell_btns[40], action="press")
    ui.verify("Reveal", [4, 4], minesweeper_store_game_state="playing")
    revealed = sum(1 for c in ui.last["minesweeper_store_board"] if c["revealed"])
    check(revealed >= 9, f"expected safe flood-fill >= 9 cells, got {revealed}")
    ui.capture("playing", "💣 10")
    # Switch difficulty intermediate (16x16, 40 mines) -> beginner (9x9, 10 mines) -> Reset.
    ui.button("中级 16×16", "SetDifficulty", "intermediate",
              minesweeper_store_difficulty="intermediate", minesweeper_store_cols=16,
              minesweeper_store_rows=16, minesweeper_store_mine_count=40,
              minesweeper_store_mines_label="💣 40")
    check(len(ui.last["minesweeper_store_board"]) == 256, "expected 256 cells on intermediate board")
    ui.capture("intermediate", "💣 40", "中级 16×16")
    ui.button("初级 9×9", "SetDifficulty", "beginner",
              minesweeper_store_difficulty="beginner", minesweeper_store_cols=9,
              minesweeper_store_mine_count=10, minesweeper_store_mines_label="💣 10")
    # Click cell (4, 4) again, then Reset via face button 🙂.
    cell_btns = re.findall(r'button #(vnode_\d+) "　"', ui.snapshot())
    ui.call("action", element_id=cell_btns[40], action="press")
    ui.verify("Reveal", [4, 4], minesweeper_store_game_state="playing")
    ui.button("🙂", "Reset", minesweeper_store_game_state="ready", minesweeper_store_elapsed=0)


class FileManagerWindow(TimerWindow):
    tick = "BootTick"
    background = ("BootTick", "__TickAll", "search_field_Tick", "prompt_dialog_Tick", "form_field_layout_Tick")

    def verify(self, event, arg=None, **expected):
        while True:
            self.remaining()
            rows = self.trace.read_bytes().split(b"\n")[:-1] if self.trace.exists() else []
            if len(rows) <= len(self.steps):
                time.sleep(0.01)
                continue
            nxt = json.loads(rows[len(self.steps)])["event"]
            if event == nxt or nxt not in self.background:
                break
            DemoWindow.verify(self, nxt, json.loads(rows[len(self.steps)])["arg"])
        DemoWindow.verify(self, event, arg, **expected)

    def check_events(self):
        for line in self.trace.read_bytes().split(b"\n")[len(self.steps):-1]:
            row = json.loads(line)
            check(row["pid"] == self.process.pid and row["event"] in self.background,
                  f"unexpected event {row['event']}")

    def wait_state(self, predicate, message, timeout=5.0):
        end = time.monotonic() + min(timeout, self.remaining())
        while time.monotonic() < end:
            self.remaining()
            rows = self.trace.read_bytes().split(b"\n")[:-1] if self.trace.exists() else []
            while len(rows) > len(self.steps):
                nxt = json.loads(rows[len(self.steps)])
                if nxt["event"] not in self.background:
                    break
                DemoWindow.verify(self, nxt["event"], nxt["arg"])
                if predicate(self.last):
                    return self.last
            if self.last and predicate(self.last):
                return self.last
            time.sleep(0.02)
        raise AssertionError(message)

    def extra_env(self):
        root = self.out / "fs_root"
        if not root.exists():
            (root / "Documents").mkdir(parents=True)
            (root / "Documents" / "spec.md").write_text("# Spec\n", encoding="utf-8")
            (root / "alpha.txt").write_text("hello spark\n", encoding="utf-8")
            (root / "beta.md").write_text("notes\n", encoding="utf-8")
            (root / ".hidden_note").write_text("secret\n", encoding="utf-8")
        return {"AUTO_FS_ROOT": str(root), "HOME": str(root)}


class PhotoGalleryWindow(FileManagerWindow):
    tick = "__TickAll"
    background = ("__TickAll", "OpenGallery", "WinCheck", "WinSend", "WinTake",
                  "asset_browser_Tick", "filter_bar_Tick", "image_viewport_Tick")
    photo_root = None

    def extra_env(self):
        root = self.photo_root or (self.out / "photo_root")
        if not root.exists():
            (root / "Trip").mkdir(parents=True)
            for rel, rgb, mtime in (
                ("sunrise.png", (240, 140, 60), 1700000100),
                ("sunset.png", (180, 70, 160), 1700000200),
                ("Trip/mountain.png", (60, 140, 210), 1700000300),
            ):
                p = root / rel
                _write_png(p, rgb)
                os.utime(p, (mtime, mtime))
        return {"AUTO_PHOTO_ROOT": str(root)}


class AutoEditWindow(FileManagerWindow):
    tick = "__TickAll"
    background = ("__TickAll", "Tick", "dock_layout_Tick", "file_dialog_Tick")
    workspace_dir = None

    def extra_env(self):
        root = self.workspace_dir or (self.out / "workspace")
        if not root.exists():
            (root / "src").mkdir(parents=True)
            (root / "src" / "hello.at").write_text(
                'fn greet() -> str {\n    return "spark"\n}\n', encoding="utf-8"
            )
            (root / "README.md").write_text("# AutoEdit Workspace\n", encoding="utf-8")
        return {"AUTO_PROJECT_DIR": str(root)}


def auto_edit(ui):
    ui.verify("Init", editor_store_ws_name="workspace", editor_store_tab_count=2,
              editor_store_active_key="tab-main", editor_store_title_active="main.at",
              editor_store_console_open=False, dock_layout_problem="", dock_layout_group_count=2)
    check(len(ui.last["editor_store_tree_nodes"]) >= 2,
          f"expected workspace tree nodes, got {ui.last['editor_store_tree_nodes']!r}")
    ui.capture("initial", "EXPLORER", "workspace", "main.at", "util.at", "Auto", "UTF-8")
    # Switch tab to util.at.
    ui.button("util.at", "TabActivate", 1, editor_store_tab=1,
              editor_store_active_key="tab-util", editor_store_title_active="util.at")
    # Open real file src/hello.at from Explorer TreeView (exercises fs.tree + File.read_text).
    press(ui, r"hello\.at", "tree_view_WantSelect", "src/hello.at",
          editor_store_tab_count=3, editor_store_title_active="hello.at")
    check("spark" in ui.last["editor_store_src_active"],
          f"unexpected file content: {ui.last['editor_store_src_active']!r}")
    # Exercise toolbar action (ActNew clears active tab & syncs code_editor).
    ui.button("新建", "ActNew", editor_store_title_active="untitled.at", editor_store_src_active="")
    # Toggle Console via StatusBar -> App.ActConsole -> dock_apply + storage persistence.
    snap = ui.snapshot()
    # StatusBar console toggle is the last unlabeled icon button in the bottom status bar.
    empty_btns = re.findall(r'button #(vnode_\d+) ""', snap)
    check(bool(empty_btns), "missing StatusBar console toggle button")
    ui.call("action", element_id=empty_btns[-1], action="press")
    ui.verify("status_bar_ToggleConsole", editor_store_console_open=True, dock_revision=1)
    ui.wait_state(
        lambda s: s.get("dock_layout_group_count") == 3 and s.get("dock_layout_seen_revision") == 1,
        "DockLayout did not project console panel",
    )
    ui.capture("console-open", "CONSOLE", "Clear", "untitled.at")
    # Clear console via ConsolePanel button.
    ui.button("Clear", "console_panel_Clear", editor_store_console="")


def auto_edit_reopened(ui):
    ui.verify("Init", editor_store_ws_name="workspace", editor_store_console_open=True,
              dock_layout_problem="", dock_layout_group_count=3)
    ui.capture("restored", "CONSOLE", "Clear", "main.at")


class ProdEditWindow(FileManagerWindow):
    tick = "__TickAll"
    background = ("__TickAll", "Tick", "file_dialog_Tick", "command_palette_Tick", "SessionTick")
    workspace_dir = None
    appdata_dir = None

    def extra_env(self):
        root = self.workspace_dir or (self.out / "workspace")
        appdata = self.appdata_dir or (self.out / "appdata")
        appdata.mkdir(parents=True, exist_ok=True)
        if not root.exists():
            (root / "src").mkdir(parents=True)
            (root / "src" / "hello.at").write_text(
                'fn greet() -> str {\n    return "spark"\n}\n', encoding="utf-8"
            )
            (root / "README.md").write_text("# Product AutoEdit Workspace\n", encoding="utf-8")
        return {"AUTO_PROJECT_DIR": str(root), "APPDATA": str(appdata)}


def prod_edit(ui):
    ui.verify("Init", editor_store_ws_name="workspace", editor_store_tab_count=1,
              editor_store_title_active="untitled.at", editor_store_console_open=False)
    check(len(ui.last["editor_store_tree_nodes"]) >= 2,
          f"expected workspace tree nodes, got {ui.last['editor_store_tree_nodes']!r}")
    ui.capture("initial", "EXPLORER", "workspace", "untitled.at", "UTF-8")
    # Open src/hello.at and README.md from Explorer TreeView (exercises back.fsys + code_editor_document_* + SessionSave).
    press(ui, r"hello\.at", "tree_view_WantSelect", "src/hello.at",
          editor_store_title_active="hello.at")
    press(ui, r"README\.md", "tree_view_WantSelect", "README.md",
          editor_store_title_active="README.md")
    # Switch tab back to hello.at (last button with that label is the editor tab, after Explorer tree).
    hello_idx = next(i for i, t in enumerate(ui.last["editor_store_tabs"]) if t["title"] == "hello.at")
    hello_btns = re.findall(r'button #(vnode_\d+) "hello\.at"', ui.snapshot())
    check(len(hello_btns) >= 2, f"expected Explorer + tab buttons for hello.at, got {len(hello_btns)}")
    ui.call("action", element_id=hello_btns[-1], action="press")
    ui.verify("TabActivate", hello_idx, editor_store_title_active="hello.at")
    ui.wait_state(
        lambda s: (ui.out / "appdata" / "auto-edit-session.json").is_file(),
        "auto-edit-session.json was not written by SessionSave",
    )
    ui.capture("tabs", "hello.at", "README.md")
    # Toggle Console via StatusBar icon button.
    empty_btns = re.findall(r'button #(vnode_\d+) ""', ui.snapshot())
    check(bool(empty_btns), "missing StatusBar console toggle button")
    ui.call("action", element_id=empty_btns[-1], action="press")
    ui.verify("status_bar_ToggleConsole", editor_store_console_open=True)
    ui.capture("console", "CONSOLE", "Clear", "hello.at")


def prod_edit_reopened(ui):
    ui.verify("Init", editor_store_ws_name="workspace", editor_store_title_active="hello.at")
    titles = [t["title"] for t in ui.last["editor_store_tabs"]]
    check("hello.at" in titles and "README.md" in titles,
          f"session restore did not reopen hello.at and README.md: {titles!r}")
    ui.capture("restored", "hello.at", "README.md")


class ProdCalendarWindow(DemoWindow):
    data_dir = None

    def extra_env(self):
        data = self.data_dir or (self.out / "cal_data")
        data.mkdir(parents=True, exist_ok=True)
        return {
            "AUTO_CALENDAR_DATA": str(data),
            "AUTO_CALENDAR_TEST_MODE": "1",
            "AUTO_CALENDAR_FAKE_DATE": "2026-06-15",
            "AUTO_CALENDAR_FAKE_TIME": "09:30",
            "AUTO_CALENDAR_FAKE_OFFSET_MIN": "480",
        }


def prod_calendar(ui):
    ui.verify("Init", calendar_store_year=2026, calendar_store_month=6,
              calendar_store_today="2026-06-15", calendar_store_selected_date="2026-06-15",
              calendar_store_view_mode="month", calendar_store_clock_ok=True,
              calendar_store_store_err="")
    ui.capture("month", "2026年6月", "＋ 新建", "无事件")
    # Navigate to next month and back to Today.
    ui.button(">", "NextMonth", calendar_store_year=2026, calendar_store_month=7)
    ui.button("Today", "Today", calendar_store_year=2026, calendar_store_month=6,
              calendar_store_selected_date="2026-06-15")
    # Switch views: week -> day -> agenda -> month.
    ui.button("周", "SetView", "week", calendar_store_view_mode="week")
    ui.button("日", "SetView", "day", calendar_store_view_mode="day")
    ui.button("日程", "SetView", "agenda", calendar_store_view_mode="agenda")
    ui.button("月", "SetView", "month", calendar_store_view_mode="month")
    # Create a real event on 2026-06-15 (persisted to AUTO_CALENDAR_DATA JSON repository).
    ui.button("＋ 新建", "OpenCreate", calendar_store_form_mode="create")
    for _ in range(60):
        if "事件标题" in ui.snapshot():
            break
        time.sleep(0.05)
    ui.type("事件标题", "Spark 评审会", "FormTitle", "calendar_store_f_title")
    ui.button("保存", "SaveForm", calendar_store_form_open=False, calendar_store_store_err="")
    check(any(e["title"] == "Spark 评审会" for e in ui.last["calendar_store_day_events"]),
          f"created event missing from day_events: {ui.last['calendar_store_day_events']!r}")
    ui.capture("event-created", "2026年6月", "Spark 评审会")


def prod_calendar_reopened(ui):
    ui.verify("Init", calendar_store_year=2026, calendar_store_month=6,
              calendar_store_selected_date="2026-06-15", calendar_store_store_err="")
    check(any(e["title"] == "Spark 评审会" for e in ui.last["calendar_store_day_events"]),
          f"persisted event missing after restart: {ui.last['calendar_store_day_events']!r}")
    ui.capture("restored", "2026年6月", "Spark 评审会")


class ProdJadeWindow(FileManagerWindow):
    tick = "__TickAll"
    background = ("__TickAll", "Tick", "DraftTick", "IndexTick", "PulseTick", "SessionTick", "WatchTick")
    workspace_dir = None
    data_dir = None

    def extra_env(self):
        ws = self.workspace_dir or (self.out / "vault")
        data = self.data_dir or (self.out / "jade_data")
        ws.mkdir(parents=True, exist_ok=True)
        data.mkdir(parents=True, exist_ok=True)
        if not (ws / "welcome.ad").exists():
            (ws / "welcome.ad").write_text(
                "# Welcome to Jade\n\n## Overview\n\nLink to [[guide]].\n",
                encoding="utf-8",
            )
            (ws / "guide.md").write_text(
                "# User Guide\n\n## Getting Started\n\nAACE native desktop check.\n",
                encoding="utf-8",
            )
        return {
            "AUTO_JADE_WORKSPACE": str(ws),
            "AUTO_PROJECT_DIR": str(ws),
            "AUTO_JADE_DATA_DIR": str(data),
            "XDG_DATA_HOME": str(data),
            "APPDATA": str(data),
        }


def _wait_jade_rendered(ui):
    for _ in range(60):
        try:
            if "welcome.ad" in ui.snapshot():
                return
        except Exception:
            pass
        time.sleep(0.05)


def prod_jade(ui):
    ui.verify("Init", dark_mode=True, editor_store_tab_count=0)
    _wait_jade_rendered(ui)
    names = sorted(n["id"] for n in ui.last["ft_nodes"])
    check(names == ["guide.md", "welcome.ad"], f"unexpected initial vault files: {names!r}")
    ui.capture("initial", "welcome.ad", "guide.md", "新建")
    # Open both vault notes (exercises fs.versioned_read + tabs + recents).
    press(ui, r"^welcome\.ad$", "OpenFile", "welcome.ad",
          editor_store_tab_count=1, editor_store_active_path="welcome.ad")
    check("Welcome to Jade" in ui.last["editor_store_active_body"],
          "welcome.ad body did not load via versioned_read")
    press(ui, r"^guide\.md$", "OpenFile", "guide.md",
          editor_store_tab_count=2, editor_store_active_path="guide.md")
    # Extract outline via autodown-core source map and switch to native autodown preview.
    ui.button("大纲", "ActOutline", editor_store_outline_open=True)
    headings = [(h.get("level"), h.get("text")) for h in ui.last.get("outline_raw_headings", [])]
    check(headings == [(1, "User Guide"), (2, "Getting Started")],
          f"unexpected outline headings: {headings!r}")
    ui.button("只读预览 (Ctrl+E)", "ActModePreview", editor_store_preview=True)
    # Create daily note on disk (exercises rust_sidecar jade_windows::jade_versioned_write).
    ui.button("今日笔记", "ActDaily", editor_store_tab_count=3)
    daily_path = ui.last["editor_store_active_path"]
    check(daily_path.endswith(".ad") and (ui.out / "vault" / daily_path).is_file(),
          f"daily note not written via jade_windows sidecar: {daily_path!r}")
    ui.button("分屏", "ActSplitToggle", split_open=True)
    ui.capture("workspace", "welcome.ad", "guide.md")


def prod_jade_reopened(ui):
    ui.verify("Init", dark_mode=True)
    _wait_jade_rendered(ui)
    names = sorted(n["id"] for n in ui.last["ft_nodes"])
    check(len(names) == 3 and "guide.md" in names and "welcome.ad" in names,
          f"daily note missing after restart: {names!r}")
    check("welcome.ad" in ui.last["recent_paths"],
          f"recents did not persist across restart: {ui.last['recent_paths']!r}")
    ui.capture("restored", "welcome.ad", "guide.md")


def photo_gallery(ui):
    ui.verify("Init", mode="grid")
    st = ui.wait_state(
        lambda s: s.get("initial_scan") is False
        and s.get("total") == 2
        and len(s.get("gal_records", [])) == 2
        and len(s.get("collection_view_rows_cache", [])) == 2
        and s.get("asset_browser_q_id") == s.get("resultQueryId")
        and s.get("asset_browser_q_id", "") != "",
        "photo gallery did not finish initial scan of 2 root photos",
    )
    check([r["label"] for r in st["gal_records"]] == ["sunset", "sunrise"],
          f"unexpected initial desc order: {st['gal_records']}")
    ui.capture("grid", "相册", "sunset", "sunrise")
    # Toggle sort desc -> asc (exercises ToggleSort on both scan and windowed lanes).
    ui.button("最新 ↓", "ToggleSort", sort_dir="asc", sort_label="最早 ↑")
    st = ui.wait_state(
        lambda s: len(s.get("gal_records", [])) == 2
        and len(s.get("collection_view_rows_cache", [])) == 2
        and [r["label"] for r in s["gal_records"]] == ["sunrise", "sunset"],
        "ToggleSort did not reverse photo order to asc",
    )
    # Search via FilterBar -> AssetBrowser -> App.GalQuery.
    ui.type("搜索资源…", "sunr", "filter_bar_Edit", "filter_bar_draft")
    press(ui, r"^搜索$", "filter_bar_Submit", ui.last["filter_bar_action_epoch"])
    st = ui.wait_state(
        lambda s: s.get("total") == 1
        and len(s.get("gal_records", [])) == 1
        and len(s.get("collection_view_rows_cache", [])) == 1
        and s["gal_records"][0]["label"] == "sunrise",
        "search for 'sunr' did not filter to sunrise",
    )
    ui.capture("search", "sunrise", "共 1 项")
    # Clear search and restore both photos.
    ui.type("搜索资源…", "", "filter_bar_Edit", "filter_bar_draft")
    press(ui, r"^搜索$", "filter_bar_Submit", ui.last["filter_bar_action_epoch"])
    st = ui.wait_state(
        lambda s: s.get("total") == 2
        and len(s.get("gal_records", [])) == 2
        and len(s.get("collection_view_rows_cache", [])) == 2,
        "clearing search did not restore 2 photos",
    )
    # Select sunrise card via CollectionView.
    rec = st["gal_records"][0]
    row = st["collection_view_rows_cache"][0]
    check(rec["label"] == "sunrise", f"expected sunrise first in asc order, got {rec}")
    press(ui, re.escape(rec["id"]), "collection_view_ItemInput",
          [row["binding"], "selection", ""],
          status_label="已选 sunrise")
    check(rec["id"] in ui.last["selection"], f"selection missing sunrise: {ui.last['selection']!r}")
    # Favorite selected photo (persists to storage:photo-gallery.favs:fav_json).
    ui.button("收藏选中", "ToggleFavSelected")
    check(len(ui.last["fav_records"]) == 1 and ui.last["fav_records"][0]["title"] == "sunrise",
          f"favorite not recorded: {ui.last['fav_records']}")
    # Open fullscreen ImageViewport viewer.
    ui.button("查看大图", "OpenSelected", mode="view", cur_title="sunrise", fav_label="❤ 已收藏")
    ui.wait_state(
        lambda s: s.get("image_viewport_seen_src", "").endswith("sunrise.png"),
        "ImageViewport did not project sunrise.png",
    )
    ui.capture("viewer", "sunrise", "返回网格", "❤ 已收藏")
    # Exercise ImageViewport controlled view requests (1:1 + More -> RotateRight).
    ui.button("1:1", "image_viewport_OneToOne", view_fit="one-to-one", view_rev=2)
    ui.button("更多", "image_viewport_ToggleMore", image_viewport_more_open=True)
    ui.button("右转90°", "image_viewport_RotateRight", view_rot=90, view_rev=3)
    # Navigate to next photo (exercises photo_neighbors on AAC/AA2R and view_ids on AAV).
    next_btns = re.findall(r'button #(vnode_\d+) "下一张"', ui.snapshot())
    check(len(next_btns) >= 1, "missing 下一张 button in viewer")
    ui.call("action", element_id=next_btns[-1], action="press")
    ui.verify("NextPhoto", mode="view", cur_title="sunset", fav_label="♡ 收藏")
    ui.capture("viewer-next", "sunset", "♡ 收藏")
    # Return to grid.
    press(ui, r"返回网格", "BackToGrid", mode="grid")
    ui.wait_state(
        lambda s: s.get("mode") == "grid" and s.get("total") == 2 and len(s.get("gal_records", [])) == 2,
        "BackToGrid did not restore 2-photo grid",
    )


def photo_gallery_reopened(ui):
    ui.verify("Init", mode="grid")
    check(len(ui.last["fav_records"]) == 1 and ui.last["fav_records"][0]["title"] == "sunrise",
          f"favorites did not persist across restart: {ui.last['fav_records']}")
    ui.wait_state(
        lambda s: s.get("initial_scan") is False
        and s.get("total") == 2
        and len(s.get("gal_records", [])) == 2
        and len(s.get("collection_view_rows_cache", [])) == 2,
        "reopened gallery did not finish scan",
    )
    ui.capture("restored", "相册", "sunset", "sunrise")


def file_manager(ui):
    ui.verify("Init", booting=True)
    st = ui.wait_state(
        lambda s: s.get("booting") is False and len(s.get("files_view", [])) == 3,
        "file manager did not finish boot listing 3 visible entries",
    )
    names = sorted(r["name"] for r in st["files_view"])
    check(names == ["Documents", "alpha.txt", "beta.md"], f"unexpected initial entries: {names}")
    ui.capture("home-list", "主目录", "Documents", "alpha.txt", "3 个项目")
    # Toggle grid / list view mode via CollectionView toolbar buttons.
    ui.button("网格", "collection_view_ViewInput",
              ["grid", ui.last["current_path"], ui.last["collection_revision"],
               ui.last["collection_view_instance_token"]], view_mode="grid")
    ui.capture("grid", "Documents", "alpha.txt")
    ui.button("列表", "collection_view_ViewInput",
              ["list", ui.last["current_path"], ui.last["collection_revision"],
               ui.last["collection_view_instance_token"]], view_mode="list")
    # Toggle hidden files on and off.
    press(ui, r"显示/隐藏隐藏项", "ToggleHidden", show_hidden=True)
    check(len(ui.last["files_view"]) >= 4 and any(r["name"] == ".hidden_note" for r in ui.last["files_view"]),
          "hidden file did not appear")
    press(ui, r"显示/隐藏隐藏项", "ToggleHidden", show_hidden=False)
    check(len(ui.last["files_view"]) == 3, "hidden file did not hide again")
    # Navigate into Documents via sidebar shortcut, then Back -> Forward -> Up.
    doc_path = str((ui.out / "fs_root" / "Documents").resolve())
    press(ui, r"文档$", "NavTo", doc_path, current_path=doc_path)
    check([r["name"] for r in ui.last["files_view"]] == ["spec.md"], "Documents listing mismatch")
    press(ui, r"后退", "GoBack")
    check(len(ui.last["files_view"]) == 3, "GoBack did not return to root")
    press(ui, r"前进", "GoForward", current_path=doc_path)
    press(ui, r"上一级", "GoUp")
    check(len(ui.last["files_view"]) == 3, "GoUp did not return to root")
    # Create a real folder inside the isolated temp root.
    press(ui, r"新建文件夹", "NewFolderOpen")
    if ui.last.get("name_dialog_open"):
        ui.wait_state(lambda s: bool(s.get("prompt_dialog_binding")), "PromptDialog did not bind")
        pbind = ui.last["prompt_dialog_binding"]
        el, _ = ui.inputs()["请输入名称"]
        ui.call("action", element_id=el, action="type_text", value="sandbox_dir")
        ui.verify("prompt_dialog_Edit", [pbind, "sandbox_dir"])
        ui.button("创建", "prompt_dialog_Submit", pbind)
    else:
        ui.type("请输入名称...", "sandbox_dir", "SetNewName", "new_modal_name")
        ui.button("创建", "CommitNew")
    check((ui.out / "fs_root" / "sandbox_dir").is_dir(), "sandbox_dir was not created on disk")
    ui.wait_state(lambda s: not s.get("name_dialog_open") and not s.get("new_modal_open")
                  and s.get("item_count_str") == "4 个项目",
                  "created folder did not settle in listing")
    check(any(r["name"] == "sandbox_dir" for r in ui.last["files_view"]), "sandbox_dir missing from listing")
    for _ in range(30):
        if "4 个项目" in ui.snapshot():
            break
        time.sleep(0.05)
    ui.capture("created", "sandbox_dir", "4 个项目")
    # Switch to grid view before exit so preference persistence is verified on reopen.
    ui.button("网格", "collection_view_ViewInput",
              ["grid", ui.last["current_path"], ui.last["collection_revision"],
               ui.last["collection_view_instance_token"]], view_mode="grid")


def file_manager_reopened(ui):
    ui.verify("Init", view_mode="grid")
    ui.wait_state(lambda s: s.get("booting") is False and len(s.get("files_view", [])) >= 3,
                  "reopened file manager did not finish boot listing")
    ui.capture("restored", "主目录", "Documents")

    def wait_state(self, predicate, message, timeout=3.5):
        end = time.monotonic() + min(timeout, self.remaining())
        while time.monotonic() < end:
            self.remaining()
            rows = self.trace.read_bytes().split(b"\n")[:-1] if self.trace.exists() else []
            while len(rows) > len(self.steps):
                nxt = json.loads(rows[len(self.steps)])
                if nxt["event"] != self.tick:
                    break
                DemoWindow.verify(self, nxt["event"], nxt["arg"])
                if predicate(self.last):
                    return self.last
            if self.last and predicate(self.last):
                return self.last
            time.sleep(0.02)
        raise AssertionError(message)


def launcher(ui):
    ui.verify("Init", visible="0", mode="palette", cat="all")
    check(len(ui.last["ranked"]) == 12 and len(ui.last["gridrows"]) == 12, "expected 12 apps")
    ui.capture("closed", "Open launcher")
    press(ui, r"Open launcher", "Open", visible="1", mode="palette")
    st = ui.wait_state(
        lambda s: s.get("command_palette_phase") == "editing"
        and len(s.get("command_palette_rows", [])) == 12,
        "CommandPalette did not settle into 12 rows",
    )
    ui.capture("palette", "Launcher", "Calculator", "Grid view")
    # Category filter rendered inside CommandPalette slot.
    ui.button("media", "PickCat", "media", cat="media")
    st = ui.wait_state(
        lambda s: len(s.get("command_palette_rows", [])) == 1
        and s["command_palette_rows"][0]["label"] == "Music",
        "media category did not filter palette to Music",
    )
    ui.button("all", "PickCat", "all", cat="all")
    ui.wait_state(lambda s: len(s.get("command_palette_rows", [])) == 12, "all category did not restore 12 rows")
    # Search inside CommandPalette input.
    binding = ui.last["command_palette_binding"]
    el, _ = ui.inputs()["Search apps…"]
    ui.call("action", element_id=el, action="type_text", value="calc")
    ui.verify("command_palette_Edit", [binding, "calc"], q="calc")
    ui.wait_state(
        lambda s: len(s.get("command_palette_rows", [])) == 1
        and s["command_palette_rows"][0]["label"] == "Calculator",
        "calc query did not filter to Calculator",
    )
    # Invoke in standalone mode -> palette receives rejected feedback cleanly.
    epoch = ui.last["command_palette_result_epoch"]
    press(ui, r"^Calculator$", "command_palette_Invoke", [binding, epoch, "011-calculator"])
    ui.wait_state(
        lambda s: "AutoOS desktop" in s.get("command_palette_rejection", ""),
        "standalone palette invoke did not surface rejection feedback",
    )
    ui.capture("palette-search", "Calculator", "AutoOS desktop")
    # Switch to Grid view and launch Calculator (persists recent to storage).
    ui.button("Grid view", "ShowGrid", mode="grid")
    ui.capture("grid", "All apps", "1 / 12 apps", "Auto Edit")
    press(ui, r"^Calculator$", "Launch", "011-calculator", last="011-calculator", visible="0")
    check(ui.last["recent"][0] == "011-calculator", "recent list did not record launch")
    ui.capture("launched", "Last launched: 011-calculator")


def launcher_reopened(ui):
    ui.verify("Init", visible="0", mode="palette")
    check(ui.last["recent"] and ui.last["recent"][0] == "011-calculator",
          f"recent did not persist: {ui.last['recent']}")
    press(ui, r"Open launcher", "Open", visible="1", mode="palette")
    ui.wait_state(
        lambda s: len(s.get("command_palette_rows", [])) == 12
        and s["command_palette_rows"][0]["heading"] == "Recent"
        and s["command_palette_rows"][0]["label"] == "Calculator",
        "reopened launcher did not surface Calculator under Recent",
    )
    ui.capture("restored", "Recent", "Calculator")


def database(ui):
    ui.verify("Init", activeTab="data", activeTable="customers", filteredCount=15,
              page=1, pageSize=10, showingText="Showing 1 - 10 of 15 rows")
    check(len(ui.last["activeRows"]) == 10 and len(ui.last["data_table_view_display_rows"]) == 10,
          "expected 10 initial customer rows")
    ui.capture("customers-p1", "Database Studio", "Alfreds Futterkiste", "第 1 / 2 页")
    # Pagination via PaginationControl -> DataTableView -> App.PageChanged.
    binding = ui.last["data_table_view_binding"]
    press(ui, r"^下一页$", "pagination_control_Next", binding, page=2,
          showingText="Showing 11 - 15 of 15 rows")
    check(len(ui.last["activeRows"]) == 5, "expected 5 rows on page 2")
    binding = ui.last["data_table_view_binding"]
    press(ui, r"^上一页$", "pagination_control_Prev", binding, page=1,
          showingText="Showing 1 - 10 of 15 rows")
    # Sort column via DataTableView header button.
    binding = ui.last["data_table_view_binding"]
    press(ui, r"^Company Name", "data_table_view_Sort", [binding, "col1"], sortCol="col1", sortDir="asc")
    binding = ui.last["data_table_view_binding"]
    press(ui, r"^Company Name", "data_table_view_Sort", [binding, "col1"], sortCol="col1", sortDir="desc")
    check(ui.last["activeRows"][0]["col1"] == "Comércio Mineiro",
          f"wrong desc sort first row: {ui.last['activeRows'][0]}")
    binding = ui.last["data_table_view_binding"]
    press(ui, r"^ID", "data_table_view_Sort", [binding, "id"], sortCol="id", sortDir="asc")
    # Search filter.
    ui.type("Filter records in customers...", "Berlin", "SearchChanged", "searchKw")
    check(ui.last["filteredCount"] == 1 and ui.last["activeRows"][0]["col1"] == "Alfreds Futterkiste",
          "search filter failed")
    ui.type("Filter records in customers...", "", "SearchChanged", "searchKw")
    check(ui.last["filteredCount"] == 15, "clearing search did not restore 15 rows")
    # Select row 1 & open record.
    binding = ui.last["data_table_view_binding"]
    press(ui, r"^1$", "data_table_view_Select", [binding, "1"], selectedId="1", selectedOnPage=True)
    ui.button("Open selected record", "OpenRecord", ["1", ui.last["browseRevision"]])
    check("Alfreds Futterkiste" in ui.last["openedRecord"], f"bad openedRecord: {ui.last['openedRecord']!r}")
    # Transaction staging -> Rollback -> Add -> Commit -> Reset DB.
    ui.button("+ Add Row", "ToggleNewRowModal", showNewRowModal=True)
    ui.type("Company / Name", "Spark Corp", "InputNameChanged", "newName")
    ui.type("Contact / Category", "ZPM", "InputContactChanged", "newContact")
    ui.type("City / Stock", "Shanghai", "InputCityChanged", "newCity")
    ui.type("Country / Price", "China", "InputCountryChanged", "newCountry")
    ui.button("Save Record", "SaveNewRow", dirtyCount=1, filteredCount=16, showNewRowModal=False)
    ui.button("↺ Rollback", "RollbackTx", dirtyCount=0, filteredCount=15)
    ui.button("+ Add Row", "ToggleNewRowModal", showNewRowModal=True)
    ui.type("Company / Name", "Spark Corp", "InputNameChanged", "newName")
    ui.button("Save Record", "SaveNewRow", dirtyCount=1, filteredCount=16)
    ui.button("✓ Commit", "CommitTx", dirtyCount=0, filteredCount=16)
    check("COMMITTED" in ui.last["txStatusMsg"], "commit message missing")
    ui.button("↺ Reset DB", "ResetDb", dirtyCount=0, filteredCount=15)
    # TreeView switch to products table.
    press(ui, r"^products ", "tree_view_WantSelect", "t/products", activeTable="products", filteredCount=12)
    ui.capture("products", "Chai Tea", "Showing 1 - 10 of 12 rows")
    # Schema tab.
    ui.button("Schema", "SelectTab", "schema", activeTab="schema")
    check("CREATE TABLE products" in ui.last["schemaDdl"] and len(ui.last["schemaColumns"]) == 6,
          "schema metadata mismatch")
    ui.capture("schema", "Column Definitions", "CREATE TABLE products")
    # SQL Console tab: preset success + preset error.
    ui.button("SQL", "SelectTab", "console", activeTab="console")
    ui.button("High-Value Products", "PresetSqlProducts")
    ui.button("▶ Run SQL (Ctrl+Enter)", "RunSql", sqlStatus="success", sqlResultCount=12)
    ui.button("Error Syntax Test", "PresetSqlError")
    ui.button("▶ Run SQL (Ctrl+Enter)", "RunSql", sqlStatus="error", sqlResultCount=0)
    check("no such table" in ui.last["sqlErrorMsg"], "missing SQL error message")
    ui.capture("sql-error", "SQL Execution Error", "no such table")


def sys_monitor(ui):
    ui.verify("Init", running="true", speedDiv=4, sys_store_backend_ok="true",
              sys_store_active_tab="processes", sys_store_perf_tab="cpu")
    check(ui.last["sys_store_cpuCount"] > 0 and ui.last["sys_store_memTotalMb"] > 0,
          "missing live CPU/memory telemetry")
    check(ui.last["sys_store_procCount"] > 0 and len(ui.last["sys_store_procsView"]) > 0,
          "missing live process list")
    check(ui.last["sys_store_hostname"] != "" and ui.last["sys_store_osName"] != "",
          "missing OS/hostname telemetry")
    check(ui.last["sys_store_cpuLine"].startswith("M 36.0 "),
          f"unexpected cpuLine: {ui.last['sys_store_cpuLine']!r}")
    check(len(ui.last["sys_store_cpu_segs"]) == 20 and len(ui.last["sys_store_mem_segs"]) == 20,
          "expected 20 CPU/memory segments")
    ui.capture("processes", "系统监视器", "后端正常", "进程列表")
    # Speed controls + live timer refresh.
    ui.button("250ms", "SetFast", speedDiv=1)
    while ui.last["tickN"] < 1:
        ui.verify("Tick")
    check(len(ui.last["sys_store_cpuHist"]) >= 2, "live tick did not append cpuHist")
    ui.button("2.5s", "SetSlow", speedDiv=10)
    ui.button("1s", "SetNormal", speedDiv=4)
    # Pause to test sorting and kill-dialog cancellation deterministically without killing any PID.
    ui.button("⏸", "Pause", running="false")
    ui.button("▶", "Play", running="true")
    ui.button("⏸", "Pause", running="false")
    # Sort columns via table headers.
    press(ui, r"^名称", "processes_SortName", sys_store_sortColumn="name")
    first_dir = ui.last["sys_store_sortDir"]
    press(ui, r"^名称", "processes_SortName", sys_store_sortColumn="name")
    check(ui.last["sys_store_sortDir"] != first_dir, "second click did not flip sort direction")
    press(ui, r"^内存", "processes_SortMem", sys_store_sortColumn="mem")
    press(ui, r"^CPU %", "processes_SortCpu", sys_store_sortColumn="cpu")
    # Select first visible process row via real button press (multiple processes may share a name).
    first_proc = ui.last["sys_store_procsView"][0]
    row_btns = re.findall(r'button #(vnode_\d+) "([^"]*)"', ui.snapshot())
    row_match = [eid for eid, lbl in row_btns if lbl.startswith(first_proc["name"] + " ")]
    check(bool(row_match), f"missing rendered process row for {first_proc['name']!r}")
    ui.call("action", element_id=row_match[0], action="press")
    ui.verify("processes_SelectProc", first_proc["pid"],
              sys_store_selected_pid=first_proc["pid"],
              sys_store_selected_proc_name=first_proc["name"])
    # Performance tab + sub-tabs (CPU / Mem / Disk / Net).
    press(ui, r"性能$", "SelectTab", "performance", sys_store_active_tab="performance")
    ui.capture("perf-cpu", "CPU 使用率实时曲线", "逻辑核心使用率", ui.last["sys_store_hostname"])
    press(ui, r"^内存 ", "performance_SelectPerf", "mem", sys_store_perf_tab="mem")
    press(ui, r"^磁盘 ", "performance_SelectPerf", "disk", sys_store_perf_tab="disk")
    press(ui, r"^网络 ", "performance_SelectPerf", "net", sys_store_perf_tab="net")
    ui.capture("perf-net", "网络吞吐速率", "系统与硬件基础信息")


def sys_monitor_reopened(ui):
    ui.verify("Init", sys_store_backend_ok="true", sys_store_active_tab="performance",
              sys_store_perf_tab="net", sys_store_sortColumn="cpu")
    ui.capture("restored", "网络吞吐速率", ui.last["sys_store_hostname"])


def realworld_reopened(ui):
    ui.verify("Init", article_store_loading=False)
    posts = {a["slug"]: a for a in ui.last["article_store_articles"]}
    check("spark-realworld-post" in posts and posts["spark-realworld-post"]["favoritesCount"] == 1,
          "realworld persistence mismatch")
    ui.capture("restored", "Spark RealWorld Post")


def charts(ui):
    ui.verify("Init", chartType="line", running="false", windowLen=12, tickN=0)
    init_line = ui.last["line_chart_path0"]
    init_area = ui.last["area_chart_a0"]
    init_donut = ui.last["donut_chart_d0"]
    check(init_line.startswith("M 40.0 ") and " L " in init_line and "260.0 L 142.0 260.0" not in init_line,
          f"bad or flat line_chart_path0: {init_line!r}")
    check(init_area.startswith("M 40.0 ") and "260.0 L 142.0 260.0" not in init_area,
          f"bad or flat area_chart_a0: {init_area!r}")
    check(len(ui.last["bar_chart_segs0"]) == 6, "missing bar_chart segments")
    check(init_donut.startswith("M") and "A100 100" in init_donut, f"bad donut_chart_d0: {init_donut!r}")
    ui.capture("line", "图表工坊", "Desktop", "Mobile", "Jan", "Jun")
    ui.button("Bar", "SetBar", chartType="bar")
    ui.capture("bar", "图表工坊", "Desktop", "Mobile")
    ui.button("Area", "SetArea", chartType="area")
    ui.capture("area", "图表工坊", "Desktop", "Mobile")
    ui.button("Donut", "SetDonut", chartType="donut")
    ui.capture("donut", "图表工坊", "Jan")
    ui.button("Line", "SetLine", chartType="line")
    ui.button("8", "SetWin8", windowLen=8)
    ui.button("▶ Play", "Play", running="true")
    # Wait for 2 streaming ticks to verify sliding-window data update and ADR-19 recompute.
    ui.verify("Tick")
    while ui.last["tickN"] < 2:
        ui.verify("Tick")
    check(ui.last["line_chart_path0"] != init_line, "line chart did not recompute after streaming Tick")
    check(len(ui.last["monthly"]) == 8, f"expected window length 8, got {len(ui.last['monthly'])}")
    ui.button("⏸ Pause", "Pause", running="false")
    ui.button("Reset", "Reset", running="false", tickN=0)
    check(len(ui.last["monthly"]) == 6 and ui.last["line_chart_path0"] == init_line,
          "Reset did not restore initial chart geometry")
    ui.capture("reset", "图表工坊", "Jan", "Jun")


def chat_reopened(ui):
    ui.verify("Init", chat_store_loading=False)
    sent, reply = ui.last["chat_store_messages"][-2:]
    check(sent["text"] == "消息测试😀" and reply["sender"] == "Bob", "lost chat history")
    ui.capture("history", "消息测试😀", "Sounds great")


def reader_reopened(ui):
    ui.verify("Init", book_store_loading=False)
    rows = {row["title"]: row for row in ui.last["book_store_books"]}
    check(rows["测试书目"]["author"] == "读者", "missing book after restart")
    check(rows["The Silent Garden"]["progress"] == 33, "lost chapter progress")
    ui.capture("restored", "测试书目")
    ui.button("Settings", "__Navigate", "/settings", pages_settings_font_size="large",
              pages_settings_line_height="compact")


def video_reopened(ui):
    ui.verify("Init", video_store_loading=False)
    movie, = [v for v in ui.last["video_store_videos"] if v["id"] == 1]
    ui.capture("restored", movie["title"])
    check(movie["views"] == 856001 and movie["likes"] == 42001, "lost view or like")


RESTORE = {"017": chat_reopened, "018": reader_reopened, "019": video_reopened,
           "020": music_missing_root, "021": blog_reopened, "022": kanban_reopened,
           "023": realworld_reopened, "025": sys_monitor_reopened, "027": file_manager_reopened,
           "028": launcher_reopened, "029": photo_gallery_reopened, "030": video_player_missing_root,
           "031-paint": paint_reopened, "041": auto_edit_reopened, "prod-edit": prod_edit_reopened,
           "prod-calendar": prod_calendar_reopened, "prod-jade": prod_jade_reopened}

DEMOS = {"016": calendar, "017": chat, "018": reader, "019": video, "020": music, "021": blog,
         "022": kanban, "023": realworld, "024": charts, "025": sys_monitor, "026": database,
         "027": file_manager, "028": launcher, "029": photo_gallery, "030": video_player,
         "031-image-viewer": image_viewer, "031-paint": paint, "038": minesweeper,
         "041": auto_edit, "prod-edit": prod_edit, "prod-calendar": prod_calendar,
         "prod-jade": prod_jade}
WINDOWS = {"016": CalendarWindow, "017": ChatWindow, "019": VideoWindow, "020": MusicWindow,
           "024": ChartsWindow, "025": SysMonitorWindow, "026": DatabaseWindow,
           "027": FileManagerWindow, "028": LauncherWindow, "029": PhotoGalleryWindow,
           "030": VideoPlayerWindow, "031-image-viewer": ImageViewerWindow, "031-paint": PaintWindow,
           "038": MinesweeperWindow, "041": AutoEditWindow, "prod-edit": ProdEditWindow,
           "prod-calendar": ProdCalendarWindow, "prod-jade": ProdJadeWindow}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--demo", choices=DEMOS, required=True)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    out = args.out.resolve()
    digest = sha256(exe.read_bytes()).hexdigest()
    window = WINDOWS.get(args.demo, DemoWindow)
    budget = 40 if args.demo == "prod-calendar" else (20 if args.demo == "prod-jade" else 8)
    report = window(exe, out, budget).run(DEMOS[args.demo])
    if report["passed"] and args.demo in RESTORE:
        second = window(exe, out / "reopened", budget)
        second.profile = out / "profile.json"
        if args.demo in ("020", "030"):
            second.missing_root = True
        elif args.demo == "prod-edit":
            second.workspace_dir = out / "workspace"
            second.appdata_dir = out / "appdata"
            check((out / "appdata" / "auto-edit-session.json").is_file(), "no saved auto-edit session")
        elif args.demo == "prod-calendar":
            second.data_dir = out / "cal_data"
            check((out / "cal_data" / "store").is_dir(), "no saved auto-calendar store")
        elif args.demo == "prod-jade":
            second.workspace_dir = out / "vault"
            second.data_dir = out / "jade_data"
            check((out / "vault" / ".auto-jade" / "recents.txt").is_file(), "no saved auto-jade recents")
        else:
            check(second.profile.is_file(), "no saved profile")
            if args.demo == "029":
                second.photo_root = out / "photo_root"
            elif args.demo == "041":
                second.workspace_dir = out / "workspace"
        again = second.run(RESTORE[args.demo])
        write_json(second.out / "report.json", again)
        report["reopened"] = again
        if not again["passed"]:
            report.update(passed=False, error="reopen " + again["error"])
    report.update(executable=str(exe), sha256=digest, demo=args.demo)
    write_json(out / "report.json", report)
    print(args.demo, report["elapsed_ms"], report.get("error", "OK"), flush=True)
    return int(not report["passed"])


if __name__ == "__main__":
    raise SystemExit(main())
