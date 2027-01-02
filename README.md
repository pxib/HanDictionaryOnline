# Kotoba

A Japanese → English desktop dictionary and offline vocabulary trainer built in Rust. The Windows executable is **Kotoba.exe**. It embeds the artwork and starter vocabulary. Japanese text uses installed fonts such as Meiryo and Yu Mincho.

The local dictionary is optional. For offline dictionary searches and supplementary word-page details, place `assets/reference.bin` beside `Kotoba.exe` as `reference.bin`. Kotoba detects it automatically on launch. When run from the project directory, it also detects `reference.bin` or `assets/reference.bin` in that directory. Without the file, Jisho searches, online deconjugation, saved vocabulary, history and quizzes remain available. Restart Kotoba after adding or replacing the file.

![Kotoba dictionary screen](assets/preview.png)

## Usage of AI

This project was developed primarily using Codex, with human-directed design, testing, evaluation, and maintenance. It is released freely for everyone to use, study, modify, and improve under the MIT License.

## First session

1. Search for a word such as 桜, さくら or sakura. Press **Ctrl+K** on the Dictionary page to focus the search box. Select a result to see its other meanings.
   Use **Ctrl+1**, **Ctrl+2**, or **Ctrl+3** for Words, Kanji, or Sentences. Press **F1** for handwriting, **F2** for the kana chart, or **F3** for radicals.
2. Select **Add to list** or **Saved** to add the word to an existing list or create a new one. The same word can belong to several lists.
3. In **My lists**, open a list and use **Add word** for your own entries. The pencil edits a saved word and its main English meaning. The trash icon removes it from this list after confirmation.
4. Open **Quiz**, choose a skill and click a list, or choose **Learn 10 new** on **Dashboard**. For multiple choice, press **1–4** or click an answer. Once graded, press **Space** or **Enter** to continue or see results. Word quizzes use the first meaning, which you can customize with the pencil.
5. Review the score and retry missed cards. Each answer updates your schedule immediately. Completed quizzes also update the totals on the Quiz page. **Resume quiz** returns to an unfinished session while Kotoba is open. Starting another quiz replaces that session.

Three editable starter lists contain 45 words. Below your saved lists in **My lists**, choose **Download** for one level or **Download all** for all five [community JLPT vocabulary decks](https://github.com/lslab/jlpt-word-list) (N5 through N1). Kotoba saves them offline and skips matching list names. Select the list under **Quiz** to practice. The Dictionary homepage fetches a page of JLPT vocabulary from Jisho in the background. The UTC date determines the page and the word of the day. **Another word** cycles through the other entries in that batch. Matching example sentences appear when available in the optional local dictionary. If Jisho is unavailable, use **Retry** to try again.

Inflected searches such as 取り戻せなかった show the matching dictionary form, grammatical analyses and conjugation chains at the bottom of the result card. The breakdown also appears when opening that result's word page.

To disable transitions and the search spinner, clear **Enable animations** under **Settings → Motion**. Kotoba saves this preference and keeps the search status visible.

## Search modes

Choose a tab under the search box. Switching tabs after a search looks up the same text in the new mode. If you have edited the text, press **Enter** to submit it. You can also type a tag before or after the query, such as `日本語 #kanji`, `猫#sentences` or `#words 桜`.

- **Words** looks up vocabulary on Jisho and in the local dictionary. Japanese sentences with punctuation also show a word breakdown.
- **Kanji** finds the individual characters in a word or phrase, in order. Try **日本語**, **みず**, **mizu**, or **water**. The embedded KANJIDIC2 data provides readings, meanings, stroke counts and radicals offline. Use the buttons on a character to search for words or sentences.
- **Sentences** searches local Japanese examples and English translations, including pinned and featured sentences. Install `reference.bin` for the larger example collection, furigana and clickable vocabulary. Paste **猫が魚を食べました。** to see the recognized words and open **食べました → 食べる**. The breakdown is an estimate. English translations appear for matching examples.

Kanji and sentence searches run locally. For more examples, **Search Tatoeba** sends the Japanese query to Tatoeba. Switching to **Words** runs a regular Jisho lookup. Use **+** to pin a translated example for sentence practice.

You can paste up to 500 characters into the search box. The offline parser compares possible word boundaries across the sentence. In **生のまま食べられる**, you can open **生**, **の**, **まま** and **食べられる** separately. The last one links to **食べる**.

Choose **Sentences**, paste **猫が魚を食べました。** and select **Morphology** in the sentence breakdown. Each row shows the surface form, lemma (base form) and predicted part of speech. Hover for the abbreviated tag. For example, **食べました** becomes **食べ → 食べる** (verb), **まし → ます** (auxiliary) and **た** (auxiliary). Without the optional dictionary, this view opens automatically.

With `reference.bin`, choose **Vocabulary** to return to clickable words. Kotoba uses the model's boundaries and lemmas to help rank dictionary matches while keeping inflections together. The model runs offline. Historical text, unfamiliar names and ambiguous kana can give incorrect results. See the [model comparison and dictionary tests](morphology-evaluation.md).

Sentence breakdowns show the kana for the form you entered. For example, **学校へ行った** shows **いった** and links to **行く**, while **実験を行った** shows **おこなった** and links to **行う**. For counts like **六匹**, the furigana covers the whole count (**ろっぴき**) and the link opens the counter (**匹**). Ambiguous readings and names can still be incorrect.

The same spelling can have different readings in one sentence. In **明日は一日休みだが、来月の一日は仕事がある。** the first 一日 means one day (**いちにち**) and the second means the first of next month (**ついたち**). Kotoba also checks the words before 行っ to distinguish **研究も行った** (**おこなった**, conducted research too) from **研究所にも行った** (**いった**, also went to the research institute).

With `reference.bin`, click the **kana with a chevron** in the Vocabulary view to see alternative readings and their meanings. Select one to update the furigana, romaji and dictionary link for that occurrence. Choices on pinned sentences are saved in `library.json` and used in **Reading in context** practice; choices on unpinned sentences last while the sentence stays in memory. Neither changes saved word cards or trains the model.

Red kana in the vocabulary list indicate weak model support (below 75%). Hover over a reading or open its menu to see the score when available. It measures the model's preference among learned alternatives. A high score can still be wrong. Some readings come directly from dictionary or grammar rules. See [reading accuracy and coverage](morphology-evaluation.md#reading-model).

## Stroke order

When a kanji has alternate forms, open **Form** in the stroke player to switch between **Default** and named [KanjiVG variants](https://kanjivg.tagaini.net/variants.html) such as **Kaisho**, **VtLst**, **KaishoVtLst** and **Hyougai**. Switching restarts the preview. Forms can differ in shape, stroke order or both.

On a word page, select a kana in the **Kana strokes** row below the headword to play its strokes. Each supported kana from the spelling and reading appears once. For kanji, choose **Stroke order** in the kanji breakdown or a kanji search result. In **Kana chart** and **Radicals**, insert a character and use **Stroke order** above the chart. Closing the preview returns to your draft.

![Stroke order preview for 永](assets/stroke-order.png)

The red line follows the current stroke. Drag the timeline, use **←** or **→** to step, and press **Space** to play or pause. **Restart** plays from the beginning. Choose **0.5×**, **1×** or **2×**, switch the pale **Guide** on or off, or enable **Loop** for repeated practice. Playback starts paused when **Enable animations** is off.

The player uses the embedded KanjiVG paths and works offline without `reference.bin`. Some rare characters have no template. See [data credits](assets/SOURCES.md) for coverage and licensing.

## Kana chart and radicals

Open **Kana chart** or **Radicals** below the Dictionary search box. Both work offline without `reference.bin`.

- Switch between **Hiragana** and **Katakana** and select a sound to insert it. Combinations such as きょ insert both kana together. **Settings → Show romaji** controls the Latin readings.
- Choose **Rare kana** to insert historical kana (ゐ, ゑ, ヰ, ヱ), archaic letters, voiced wa-row katakana, small-kana extensions, Ainu phonetic katakana, and iteration and sound marks. Hover over a tile for its usage and Unicode code point. The chart shows only characters supported by your available fonts. Installing [BabelStone Han](https://www.babelstone.co.uk/Fonts/Han.html) (`BabelStoneHan.ttf`) on Windows makes additional historical kana available after restarting Kotoba.
- Browse the 214 classical radicals by stroke count, or filter by form, English meaning or number. For example, enter 氵, water or 85 to find 水. Select a radical to see kanji ordered by total stroke count. Hover over a kanji for meanings and readings, then select it to add it to your draft. Each kanji is indexed under its single KANJIDIC2 classical radical.

Switch tabs to mix kanji and kana. Choose **Use text** to return the draft to the search box, **Search** to submit it, or **Esc** to discard your edits.

## Read printed Japanese from an image

On Windows, press **Ctrl+Shift+O** while Kotoba is running, even when minimized. Drag over text to open the OCR result or press **Esc** to cancel.

Press **Ctrl+O** from any Kotoba page while no dialog is open, or select **OCR** on the Dictionary page. You can also paste a screenshot directly with **Ctrl+V**. Ordinary text pastes still work.

1. Choose **Paste image** to read a copied image. On Windows, **Select area** hides Kotoba and freezes the desktop while you drag a rectangle around the text. Release to read it, or press **Esc** to cancel the selection. This leaves the clipboard unchanged.
2. Check the preview. **Auto** checks the gaps between lines as well as the shape of the crop. If the reading order is wrong, choose **Horizontal** for rows read left to right or **Vertical** for upright characters in columns read from right to left. Changing the direction reads the image again and replaces any edits in the preview.
3. Choose how to handle **Line breaks**. **Smart** is the default. It joins wrapped lines without spaces, so 突 at the end of one line and 然 at the start of the next become 突然. It uses spacing, indentation, line length and punctuation to keep likely paragraph breaks. **Preserve** keeps every detected line or column break, useful for lyrics and lists. **Remove** joins everything without spaces.
4. Review the result. Switching line-break modes keeps character corrections and reapplies the detected layout, so make any manual line-break edits last. **Use text** replaces the search box without submitting it. **Search** looks up the text in the current mode. Close the dialog to keep your original query.

Recognition runs locally on the CPU without Python, a GPU, or `reference.bin`, using a primary Japanese classifier paired with a companion offline Latin classifier for mixed upright and italic spans. It boosts colored links while preserving antialiasing, adapts to shaded backgrounds and splits lines bridged by sidebar borders. Kotoba keeps the capture in memory and does not save or upload the image. Submitting a **Words** search sends the edited query to Jisho as usual.

In horizontal text, Kotoba keeps raised references such as `[14]` and `[注釈2]` in the preview. It measures the surrounding kana separately. Remove any references you don't want in the query before choosing **Search**.

For best results, crop closely around one block of high-contrast print on a plain background. Include a little margin and exclude surrounding controls, furigana and decorations. The model reads Japanese kanji, kana, digits, basic Latin letters and selected punctuation. Check small kana, numbers and mixed Japanese and Latin text carefully. If thin strokes or adjacent digits run together, zoom in before capturing the text. Rotated punctuation, mixed layouts and busy backgrounds can also cause mistakes. Images are limited to 16,777,216 pixels and queries to 500 characters.

## Handwriting

![Drawing 本 with joined strokes to complete 日本](assets/handwriting.png)

On the Dictionary page, select **Handwriting** (the pencil beside **Search** in a narrow window). Draw one kanji, hiragana or katakana character in the square. Each time you lift the pen or release the mouse, Kotoba ranks 16 matches. **Undo** removes the last stroke and **Clear pad** starts the character over.

Use **Stabilizer** at the top of the pad to reduce wobble. **Light** is the default. Try **Strong** for a shaky mouse or **Off** for the original lines. Changing the level redraws the current character and updates the matches without requiring you to write it again. Kotoba remembers the level even when personalization is off.

Choose a match to insert it in the editable search text and clear the pad for the next character. You can mix typing and drawing, place the caret, or select text to replace it. **Use text** returns to the search box. **Search** submits the query as usual. **Esc** discards the draft.

Recognition runs on your device without `reference.bin`. Every installation includes the same neural network and 6,608 stroke templates. The network recognizes the shape of the ink, including some heavily abbreviated forms. The stroke matcher considers the path of the pen, allowing for joined and reordered strokes. Adjacent characters in the search text give a small boost to candidates that form known two-character words. Cursive coverage varies by character. If the intended match is missing, separate a few strokes and try again.

**Settings → Handwriting** controls personalization. By default, Kotoba remembers the matches you keep when you choose **Use text** or **Search**. Removing a character before accepting the draft or cancelling the dialog discards that feedback. Similar shapes can bring your preferred matches higher in the list on later searches.

Kotoba stores up to 512 character choices and compact shape signatures in your local `library.json`. People using the same library share those preferences. Separate Windows accounts normally have separate libraries. Your choices leave the shared model unchanged. Kotoba relearns preferred matches when you upgrade from the original 16-epoch model. The updates for joined 光 and modern handwriting preserve preferences learned with the 26-epoch model. Your personalization and stabilizer settings carry over.

Turn off **Personalize handwriting matches** to pause learning and ignore saved preferences, or choose **Reset handwriting** to erase them. Kotoba never saves the original pen strokes or sends the handwriting data to a service. The selected search mode determines where the submitted text goes.

## Learning with Dashboard

![Dashboard with sample study activity](assets/dashboard.png)

The daily button starts with up to 20 due cards, oldest first. Once these are clear, it introduces up to 10 new cards. The charts show the next seven days of scheduled reviews and the past seven days of answers, including today. Days follow the computer’s local calendar.

- Select an exercise to practice up to 10 cards across all lists, starting with due cards. **Quiz** and **My lists** let you practice every eligible item in a single list. The selected skill also controls which progress appears under saved words.
- **Word meanings** shows the word and reading. **Word readings** asks for kana using the spelling and English meaning. **Listening** hides the word until you answer. Select **Play audio** or press **Space** to hear it using the TTS layers in Settings. **Skip** leaves the schedule and score unchanged. Add a reading to handwritten kanji words to enable listening and word reading practice.
- **Kanji meanings**, **Kanji readings** and **Kanji recognition** use individual characters from your saved words. Recognition asks you to choose the character for an English meaning. A dot in a reading marks the following kana. Select the feedback card to open the source word. Character exercises work without `reference.bin`.
- **Handwriting** asks you to draw one kanji from its meaning, readings and a saved word with the character hidden. Use **Undo** or **Clear pad** to revise your strokes, then press **Enter** or select **Check answer**. Kotoba compares its best offline match to the expected kanji. When several characters look similar, the quiz uses the stroke count to break ties. Joined strokes are allowed. You can review **Stroke order** or use **Count as correct** if recognition missed your answer. **Skip** leaves progress unchanged. Practice strokes stay out of your saved handwriting profile.
- Multiple choice always checks your answer immediately. The quiz favors alternatives from your list with similar grammar, sounds or kanji shapes. Kotoba also draws from a small built-in vocabulary for short lists. It filters known alternate readings, overlapping definitions and listening homophones.
- Each skill has its own [FSRS schedule](https://docs.rs/fsrs/7.0.0/fsrs/). Kotoba uses a 90% retention target. Correct answers count as **Good** and schedule the next review at least one day later. Misses count as **Again** and return after ten minutes. Practice, including early retries, updates the same schedule. A miss appears under **Weak areas** until two correct answers in a row. **Mastered** means two or more consecutive successes and at least 21 days of long-term stability.
- A word shares progress wherever its spelling and reading match. The Dashboard uses the first saved copy’s definition. A kanji shares progress across all words containing it. Removing the last copy stops its reviews. Adding it again restores its progress.

![Practicing 本 in the handwriting quiz](assets/handwriting-quiz.png)

## Sentence practice

Open **Dashboard → Sentences** to pick a skill. You can also choose a sentence exercise from the quiz selector in a list. The daily queue mixes new sentences with vocabulary and kanji and prioritizes due reviews. Each sentence has an independent schedule for each skill. Missing words and readings also track which word you practiced.

- **Comprehension** asks for the meaning of written Japanese. **Show furigana** offers reading help when the dictionary is installed.
- **Missing word** hides one occurrence of a saved word. Use the English translation and the surrounding Japanese to fill it in. **Reading in context** asks for the pronunciation of the marked word.
- **Sentence listening** asks for a translation after playback. **Dictation** asks you to write the Japanese. Both use the existing Edge audio cache or Windows speech. **Jisho only** cannot play sentences. You can skip an unavailable recording without changing its schedule.
- **Reconstruction** uses shuffled pieces of the source sentence. Click to build a sentence, **Undo** to take back a piece or **Reset** to start over.

By default, choose **Show answer** to compare your response with the original and its translations. Use **1** for **Again** or **2** for **Got it**. The answer panel supports pronunciation and dictionary links.

Enable **Automatic check** on a sentence question or under **Settings → Sentence practice**. Kotoba saves this preference locally. Press **Enter** or select **Check answer** to grade your response and update FSRS. **I don’t know** records a miss. **Skip** leaves progress unchanged.

Automatic checking compares against the saved translations or Japanese source. It handles capitalization and punctuation differences, kana variants and, in dictation, kana in place of kanji with available furigana. It can miss valid paraphrases, alternate readings and different word orders. Use **Count as correct** before advancing to replace a miss without adding a review. Typed responses stay in the current session.

Kotoba selects up to three dictionary examples per saved word, plus matching featured examples. New exercises favor recently practiced or difficult words, shorter sentences and familiar kanji. These estimates use your local learning history. The twelve built-in examples remain available from Dashboard without the optional dictionary.

Use **+** beside a word-page example or a **View more sentences** result to pin it for offline study. Pinned examples retain their translations and credits in `library.json`. Scroll below **Dashboard → Sentences** to practice or unpin one. Unpinning keeps the schedule and any copy still available through saved vocabulary. Practice does not fetch Tatoeba results automatically.

## Word pages

Click a dictionary result, the featured Japanese word, a saved word, or a quiz word after answering. **Back**, **Esc**, and **Alt+Left** return to the previous word, list, quiz or search. Your filter and scroll position are preserved.

![A word page for 食べる](assets/word-page.png)

Each page shows the available meanings and readings. Try **食べる** for examples and verb forms, or **木漏れ日** for alternative spellings and a multi-kanji breakdown. Select an individual kanji to see readings, stroke count, radical and other words using that character. A dot in a kun reading marks the kana following the kanji. Select another spelling or a related word to open its page.

Muted green and terracotta pitch-accent contours mark high and low morae for available dictionary headword readings. Short colour transitions and solid steps mark pitch changes within a typographic region, while dashed vertical connectors join furigana and ordinary kana when their drawing levels differ.

Select **Pronunciation** to hear a word on Windows. Click an active speaker button to stop playback, or click another to switch immediately. Under **Settings → TTS layers**, choose Automatic (Jisho → Edge → Windows), Edge first, or a single source. Jisho looks up recordings by exact spelling and reading. Edge TTS sends the reading to Microsoft's online speech service and uses the Japanese Nanami neural voice. Windows TTS speaks the reading using an installed Japanese speech voice and works offline. The first lookup displays **Loading…** until audio is ready. Successfully played Jisho and Edge audio is cached in the `audio-cache` folder next to `library.json` for offline playback (automatically pruned to 100 MiB). **Settings → TTS layers** displays the current cache size and provides a **Clear audio cache** button. The selected layers are saved in your library.

Click the speaker next to a Japanese example sentence to hear the full sentence, including the featured example on the Dictionary page. Sentence playback uses Edge or Windows TTS according to your selected layers. Edge sentence audio is also cached for offline playback.

Select **View more sentences** below the meanings to search [Tatoeba](https://tatoeba.org/) for additional Japanese examples with English translations. The dialog supports loading more results, copying sentence pairs and playing Japanese pronunciation. Each sentence shows its contributor and licence. This lookup sends the displayed Japanese word to Tatoeba only when requested.

Examples, usage notes and conjugations depend on the entry. Select **View conjugations** to open a scrollable, resizable dialog with basic verb and adjective forms, readings, search, and dropdown filters for the language variety (All, Modern, Kansai, Classical or Regional Japanese) and conjugation category. Close it with the close button or Esc. JLPT labels appear when provided by Jisho. Opening a page doesn't send your vocabulary to any service. Your own definitions stay in your lists and continue to be used for quizzes.

## Data and network

- **Words** searches go to [Jisho](https://jisho.org) over HTTPS in a background thread. A lookup shows the first page of results with each entry's matching or first written form, reading and English senses. When a deconjugation is verified, recovered entries and exact headword matches appear first, with other results available under a collapsed **Other results** section. Availability depends on this third-party service.
- Saved lists, quiz totals, FSRS schedules, daily answer counts and up to 30 successful searches are stored locally in `%LOCALAPPDATA%\Kotoba\data\library.json` on Windows. Use **ⓘ → Copy library location** for the exact path. Older libraries retain their lists and totals. Per-skill schedules and daily history begin with your first answer in this version. Close the app before restoring a backup. The file is ordinary JSON.
- **History** opens cached results without a network request. Clearing history removes these cached results and keeps saved lists. Partial matches in saved, cached and starter vocabulary work offline. With `reference.bin`, offline searches also cover exact Japanese spellings and readings, inflected forms such as 食べました, and romaji converted to hiragana. Without the file, Kotoba verifies deconjugation candidates using Jisho's grammatical labels and generates conjugations from available part-of-speech information. Additional dictionary examples, alternative spellings, lexical romaji spacing and lists of related words require the reference file. Broad English word searches need Jisho.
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
Word pages show **Freq #** for exact spellings in the [Japanese subtitle frequency list](https://github.com/hermitdave/FrequencyWords/blob/master/content/2016/ja/ja_50k.txt). Rank 1 is the most frequent. Kotoba bundles the list for both Jisho and local searches. Different readings share a spelling’s rank, and words outside the list have no badge.

