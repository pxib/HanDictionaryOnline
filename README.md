# Kotoba

A Japanese → English desktop dictionary and offline vocabulary trainer built in Rust. The Windows executable is **Kotoba.exe**. It embeds the artwork and starter vocabulary. Japanese text uses installed fonts such as Meiryo and Yu Mincho.

The local dictionary is optional. For offline dictionary searches and supplementary word-page details, place `assets/reference.bin` beside `Kotoba.exe` as `reference.bin`. Kotoba detects it automatically on launch. When run from the project directory, it also detects `reference.bin` or `assets/reference.bin` in that directory. Without the file, Jisho searches, online deconjugation, saved vocabulary, history and quizzes remain available. Restart Kotoba after adding or replacing the file.

![Kotoba dictionary screen](assets/preview.png)

## First session

1. Search for a word such as 桜, さくら or sakura. Press **Ctrl+K** on the Dictionary page to focus the search box. Select a result to see its other meanings.
2. Select **Add to list** or **Saved** to add the word to an existing list or create a new one. The same word can belong to several lists.
3. In **My lists**, open a list and use **Add word** for your own entries. The pencil edits a saved word and its main English meaning. The trash icon removes it from this list after confirmation.
4. Choose **Start quiz**. Answer with keys **1–4** or the mouse and press **Enter** to continue. Each word appears once in random order. Short lists draw extra answer choices from the starter vocabulary. The quiz uses the first meaning, which you can customize with the pencil.
5. Review the score and retry missed words. Completed quizzes update the totals on the Quiz page. Unfinished sessions are kept only while the app is open.

Three editable starter lists contain 45 words. The word of the day rotates through 12 entries with examples based on the UTC date at launch.

Inflected searches such as 取り戻せなかった show the matching dictionary form, grammatical analyses and conjugation chains at the bottom of the result card. The breakdown also appears when opening that result's word page.

To disable transitions and the search spinner, clear **Enable animations** under **Settings → Motion**. Kotoba saves this preference and keeps the search status visible.

## Word pages

Click a dictionary result, the featured Japanese word, a saved word, or a quiz word after answering. **Back**, **Esc**, and **Alt+Left** return to the previous word, list, quiz or search. Your filter and scroll position are preserved.

![A word page for 食べる](assets/word-page.png)

Each page shows the available meanings and readings. Try **食べる** for examples and verb forms, or **木漏れ日** for alternative spellings and a multi-kanji breakdown. Select an individual kanji to see readings, stroke count, radical and other words using that character. A dot in a kun reading marks the kana following the kanji. Select another spelling or a related word to open its page.

Muted green and terracotta pitch-accent contours mark high and low morae for available dictionary headword readings. Short colour transitions and solid steps mark pitch changes within a typographic region, while dashed vertical connectors join furigana and ordinary kana when their drawing levels differ.

Select **Pronunciation** to hear a word on Windows. Under **Settings → TTS layers**, choose Automatic (Jisho → Edge → Windows), Edge first, or a single source. Jisho looks up recordings by exact spelling and reading. Edge TTS sends the reading to Microsoft's online speech service and uses the Japanese Nanami neural voice. Windows TTS speaks the reading using an installed Japanese speech voice and works offline. The first lookup displays **Loading…** until audio is ready. Successfully played Jisho and Edge audio is cached in the `audio-cache` folder next to `library.json` for offline playback. The selected layers are saved in your library.

Click the speaker next to a Japanese example sentence to hear the full sentence, including the featured example on the Dictionary page. Sentence playback uses Edge or Windows TTS according to your selected layers. Edge sentence audio is also cached for offline playback.

Select **View more sentences** below the meanings to search [Tatoeba](https://tatoeba.org/) for additional Japanese examples with English translations. The dialog supports loading more results, copying sentence pairs and playing Japanese pronunciation. Each sentence shows its contributor and licence. This lookup sends the displayed Japanese word to Tatoeba only when requested.

Examples, usage notes and conjugations depend on the entry. Select **View conjugations** to open a scrollable, resizable dialog with basic verb and adjective forms, readings, search, and dropdown filters for the language variety (All, Modern, Kansai, Classical or Regional Japanese) and conjugation category. Close it with the close button or Esc. JLPT labels appear when provided by Jisho. Opening a page doesn't send your vocabulary to any service. Your own definitions stay in your lists and continue to be used for quizzes.

## Data and network

- Submitted searches go to [Jisho](https://jisho.org) over HTTPS in a background thread. A lookup shows the first page of results with each entry's matching or first written form, reading and English senses. When a deconjugation is verified, recovered entries and exact headword matches appear first, with other results available under a collapsed **Other results** section. Availability depends on this third-party service.
- Saved lists, quiz totals and up to 30 successful searches are stored locally in `%LOCALAPPDATA%\Kotoba\data\library.json` on Windows. Use **ⓘ → Copy library location** for the exact path. Close the app before restoring a backup. The file is ordinary JSON.
- **History** opens cached results without a network request. Clearing history removes these cached results and keeps saved lists. Partial matches in saved, cached and starter vocabulary work offline. With `reference.bin`, offline searches also cover exact Japanese spellings and readings, inflected forms such as 食べました, and romaji converted to hiragana. Without the file, Kotoba verifies deconjugation candidates using Jisho's grammatical labels and generates conjugations from available part-of-speech information. Additional dictionary examples, alternative spellings, lexical romaji spacing and kanji details require the reference file. Broad English searches need Jisho.
- When loading fails, the app protects the existing file by disabling writes and displays a warning. Back up the file before repairing it.

## Build and test

Use a recent stable Rust toolchain and the MSVC build tools on Windows. Run from the project directory.

```powershell
cargo run --release --locked
cargo test --release --locked
cargo clippy --release --locked --all-targets --no-deps -- -D warnings
```

The optional live test sends lookups for 猫, 食べました and deconjugation candidates to Jisho.

```powershell
cargo test --release --locked dictionary::tests::live -- --ignored
```

The build produces `target/release/kotoba.exe` without the reference data. The copy at the project root is provided for convenience. The full test suite uses `assets/reference.bin` for dictionary-dependent tests. The UI uses egui and egui-winit. The hdrshot-egui-backend software rasterizer converts egui meshes into CPU pixels and softbuffer presents them in a winit window. The application does not initialize a GPU rendering API.

## Sources

See [reference data and attribution](assets/SOURCES.md) for KANJIDIC2, JMdict, Tatoeba and instructions for rebuilding the offline index.

Online entries come from [Jisho](https://jisho.org/about), including [JMdict](https://www.edrdg.org/wiki/index.php/JMdict-EDICT_Dictionary_Project) © Electronic Dictionary Research and Development Group. Condensed JMdict entries retain the [CC BY-SA 4.0 licence](https://creativecommons.org/licenses/by-sa/4.0/). See the [EDRDG licence and attribution statement](https://www.edrdg.org/edrdg/licence.html).

The banner is an original generated illustration. The [artwork notes](assets/illustration.md) include the tool and prompt.
