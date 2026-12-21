# Forms and constructions for 行く

This working inventory has 408 numbered examples. The opening inventory has 98 rows. Akebi’s public listing describes deconjugation and gives examples. The reported count of 97 remains unverified. [Akebi on Google Play](https://play.google.com/store/apps/details?hl=en_GB&id=com.craxic.akebifree)

## Advanced lookup in Han Dictionary

The **Conjugations** panel shows `行こう`, `行かない`, `行かれる`, and the continuative stem `行き`. It also shows the commands `行け` and `行くな`, the causative `行かせる`, and the causative-passive forms `行かせられる` and `行かされる`. Search recognizes the commands and inflected causative forms, including `行かせた` and `行かされなかった`. [Current conjugation rules](src/conjugation.rs) · [Japan Foundation causative-passive guide](https://www.irodori.jpf.go.jp/assets/data/pre-intermediate/pdf/ZZ_L16.pdf#page=30)

Contraction lookup shows how the searched form was built. Searching `行っちゃった` finds `行く`, shows `行ってしまった`, and links to `〜てしまう`. It also recognizes contractions of `〜ている`, `〜ておく`, and the obligation patterns `〜なきゃ` and `〜なくちゃ`. [Han Dictionary grammar data](data/grammar.json) · [Japanese Ministry of Education contraction examples](https://www.mext.go.jp/a_menu/nihongo_kyoiku/kyoiku/seikatsusha/h25_nihongo_program_a/pdf/a_34_1.pdf#page=12)

Direct search also recognizes `〜ことにする`, `〜ことになる`, and `〜が早いか`. Searching `行かないことにした` finds `行く`, shows `行かない + ことにした`, and links to the explanation. For `行く` and `来る`, the Advanced Modern Japanese list gives usage notes for `いらっしゃる` and `参る` and links to their dictionary entries. [Japan Foundation on こと](https://www.jpf.go.jp/j/project/japanese/teach/tsushin/grammar/201112.html) · [Japan Foundation respectful and humble expressions](https://www.irodori.jpf.go.jp/assets/data/pre-intermediate/pdf/ZZ_L16.pdf#page=27)

Choose an **Advanced** list in the **Conjugations** panel to apply the patterns below to a verb. For example, `読む` gives `読んじゃう` and `読まへん`, and `書ける` can be analyzed as the modern potential or as the classical attributive of completive `り`. The historical ending and realis forms of modern ichidan verbs are available where a classical class or counterpart is known. The forms are generated from the grammar patterns, so their use still depends on context and region. [Japan Foundation Kansai guide](https://www.jpf.go.jp/j/kansai/clip/images/page/activity/kansaiben01.pdf#page=7) · [Taishukan on classical nidan verbs](https://ec2-35-76-248-42.ap-northeast-1.compute.amazonaws.com/kokugo/media/blog/?act=detail&id=578)

## Modern Japanese

### Initial inventory (1–98)

#### **1. Dictionary form based（15）**

| #  | Japanese | Function                   |
| -- | -------- | -------------------------- |
| 1  | 行くな      | Negative imperative        |
| 2  | 行くの      | Emphatic nominalization    |
| 3  | 行くこと     | Nominalization             |
| 4  | 行くことができる | Ability                    |
| 5  | 行くことがある  | Occasionally               |
| 6  | 行くことにする  | Decide to                  |
| 7  | 行くことになる  | It is decided              |
| 8  | 行く前に     | Before                     |
| 9  | 行くが早いか   | As soon as                 |
| 10 | 行くともなく   | Without intent             |
| 11 | 行くべき     | Should                     |
| 12 | 行くまい     | Formal negative volitional |
| 13 | 行くみたい    | Seems that                 |
| 14 | 行くそう     | Hearsay                    |
| 15 | 行くらしい    | Apparently                 |

#### **2. ます stem based（24）**

| #  | Japanese | Function               |
| -- | -------- | ---------------------- |
| 16 | 行き       | ます stem                |
| 17 | 行きたい     | First-person desire    |
| 18 | 行きたがる    | Third-person desire    |
| 19 | 行きはしない   | Strong negation        |
| 20 | 行きゃしない   | Casual strong negation |
| 21 | 行きながら    | While doing            |
| 22 | 行きがち     | Tends to               |
| 23 | 行き方      | Way of doing           |
| 24 | 行きそう     | Looks like             |
| 25 | 行きやがる    | Extremely rude         |
| 26 | 行きにくい    | Difficult to           |
| 27 | 行きやすい    | Easy to                |
| 28 | 行き過ぎる    | Do too much            |
| 29 | 行きに行く    | Go and do              |
| 30 | 行きに来る    | Come and do            |
| 31 | 行きます     | Polite                 |
| 32 | 行きません    | Polite negative        |
| 33 | 行きました    | Polite past            |
| 34 | 行きませんでした | Polite negative past   |
| 35 | 行きましょう   | Polite volitional      |
| 36 | 行きまして    | Polite connective      |
| 37 | 行きますれば   | Polite conditional     |
| 38 | 行き為さい    | Polite imperative      |
| 39 | 行きな      | Short imperative       |

#### **3. ない stem based（13）**

| #  | Japanese   | Function               |
| -- | ---------- | ---------------------- |
| 40 | 行かない       | Negative               |
| 41 | 行かないで      | Without doing          |
| 42 | 行かなくて      | Negative て form        |
| 43 | 行かなかった     | Negative past          |
| 44 | 行かなければ     | Negative conditional   |
| 45 | 行かなければよかった | Negative wish          |
| 46 | 行かなかろう     | Negative conjecture    |
| 47 | 行かなくていい    | Don't have to          |
| 48 | 行かなくてはいけない | Compulsion             |
| 49 | 行かなくちゃ     | Informal compulsion    |
| 50 | 行かなければならない | Obligation             |
| 51 | 行かなければいけない | Alternative obligation |
| 52 | 行かなきゃ      | Informal obligation    |

`行かなかろう` expresses conjecture, roughly `行かないだろう`. [Japan Foundation on conjecture](https://www.kyozai.jpf.go.jp/kyozai/material/BMA00016/ja/render.do)

#### **4. 敬語（2）**

| #  | Japanese | Function |
| -- | -------- | -------- |
| 53 | いらっしゃる   | 尊敬語 (respectful form for someone else's action) |
| 54 | 参る       | 謙譲語 (humble form for one's own action) |

#### **5. Archaic ず based（4）**

| #  | Japanese | Function                     |
| -- | -------- | ---------------------------- |
| 55 | 行かず      | Archaic negative             |
| 56 | 行かずに     | Without doing                |
| 57 | 行かぬ      | Alternative archaic negative |
| 58 | 行かん      | Colloquial negative          |

#### **6. Passive/causative based（5）**

| #  | Japanese | Function                     |
| -- | -------- | ---------------------------- |
| 59 | 行かれる     | Passive                      |
| 60 | 行かせる     | Causative                    |
| 61 | 行かす      | Alternative causative        |
| 62 | 行かせられる   | Causative-passive            |
| 63 | 行かされる    | Contracted causative-passive |

#### **7. Others（5）**

| #  | Japanese | Function    |
| -- | -------- | ----------- |
| 64 | 行け       | Imperative  |
| 65 | 行けば      | Conditional |
| 66 | 行けばよかった  | Wish/regret |
| 67 | 行ける      | Potential   |
| 68 | 行こう      | Volitional  |

#### **8. て form based（24）**

| #  | Japanese  | Function                      |
| -- | --------- | ----------------------------- |
| 69 | 行って       | て form                        |
| 70 | 行ってあげる    | Give a favour                 |
| 71 | 行ってくれる    | Receive a favour from someone |
| 72 | 行って貰う     | Have someone do               |
| 73 | 行って行く     | Continuing change             |
| 74 | 行って居る     | Continuous action             |
| 75 | 行って置く     | Preparatory action            |
| 76 | 行ってしまう    | Completed action              |
| 77 | 行っちゃう     | Casual completion             |
| 78 | 行っちまう     | Alternative casual completion |
| 79 | 行ってよかった   | Glad that                     |
| 80 | 行って見る     | Try doing                     |
| 81 | 行ってほしい    | Request/desire                |
| 82 | 行ってある     | Resultant state pattern. The standard use takes a transitive verb, as in 名前が書いてある. |
| 83 | 行ってから     | After doing                   |
| 84 | 行って来る     | State change                  |
| 85 | 行ってはならない  | Prohibition                   |
| 86 | 行ってはいけない  | Prohibition                   |
| 87 | 行ってはだめ    | Prohibition                   |
| 88 | 行っては      | Suggestion                    |
| 89 | 行ってもいい    | Permission                    |
| 90 | 行ってもかまわない | Alternative permission        |
| 91 | 行っても      | Even if                       |
| 92 | 行ってすみません  | Apology                       |

For the standard `〜てある` pattern describing a state left by an intentional action, use a transitive example such as `名前が書いてある`. [Japan Foundation on 〜てある](https://www.irodori.jpf.go.jp/assets/data/Grammar_all.pdf#page=168)

#### **9. た form based（6）**

| #  | Japanese | Function              |
| -- | -------- | --------------------- |
| 93 | 行った      | Past                  |
| 94 | 行ったから    | Reason                |
| 95 | 行ったり     | Representative action |
| 96 | 行ったら     | Conditional           |
| 97 | 行ったばかり   | Just happened         |
| 98 | 行ったほうがいい | Suggestion            |\

---

### Additional modern constructions (99–188)

#### **1. Dictionary form based**

| #   | Form        | Meaning                |
| --- | ----------- | ---------------------- |
| 99  | 行くはず        | Supposed to go         |
| 100 | 行くつもり       | Intend to go           |
| 101 | 行く予定        | Scheduled to go        |
| 102 | 行くわけだ       | Naturally, one goes    |
| 103 | 行くわけではない    | Not necessarily going  |
| 104 | 行くわけがない     | No way one would go    |
| 105 | 行くべからず      | Must not go (literary) |
| 106 | 行くべく        | In order to go         |
| 107 | 行くべきだった     | Should have gone       |
| 108 | 行くに違いない     | Must surely go         |
| 109 | 行くに決まっている   | Definitely going       |
| 110 | 行くに越したことはない | Better to go           |
| 111 | 行くにしても      | Even assuming one goes |
| 112 | 行くにせよ       | Even if one goes       |
| 113 | 行くにしろ       | Even if one goes       |
| 114 | 行くものだ       | Generally one goes     |
| 115 | 行くものではない    | One should not go      |
| 116 | 行くところだ      | About to go            |
| 117 | 行くかもしれない    | Might go               |
| 118 | 行くしかない      | No choice but to go    |

#### **2. 連用形・ます stem based**

| #   | Form     | Meaning                       |
| --- | -------- | ----------------------------- |
| 119 | 行き始める    | Start going                   |
| 120 | 行き続ける    | Continue going                |
| 121 | 行き終える    | Finish going                  |
| 122 | 行きかける    | Begin to go                   |
| 123 | 行きかねる    | Find oneself unable to go     |
| 124 | 行きかねない   | Might go (undesirable)        |
| 125 | 行き得る     | Could possibly go             |
| 126 | 行き得ない    | Cannot possibly go            |
| 127 | 行き損なう    | Fail to go                    |
| 128 | 行きそびれる   | Miss the opportunity to go    |
| 129 | 行き忘れる    | Forget to go                  |
| 130 | 行き直す     | Go again                      |
| 131 | 行き慣れる    | Become accustomed to going    |
| 132 | 行き飽きる    | Get tired of going            |
| 133 | 行きっこない   | Absolutely no chance of going |
| 134 | 行きづらい    | Hard to go                    |
| 135 | 行きたくない   | Don't want to go              |
| 136 | 行きたかった   | Wanted to go                  |
| 137 | 行きたくなかった | Didn't want to go             |
| 138 | 行きたければ   | If one wants to go            |

#### **3. 未然形・negative based**

| #   | Form         | Meaning                       |
| --- | ------------ | ----------------------------- |
| 139 | 行かざるを得ない     | Have no choice but to go      |
| 140 | 行かざるべき       | Ought not to go (literary)    |
| 141 | 行かずとも        | Even without going            |
| 142 | 行かずして        | Without having gone           |
| 143 | 行かずじまい       | End up never going            |
| 144 | 行かない限り       | Unless one goes               |
| 145 | 行かないわけにはいかない | Cannot avoid going            |
| 146 | 行かないことにする    | Decide not to go              |
| 147 | 行かないほうがいい    | Better not to go              |
| 148 | 行かないまま       | Remain without going          |
| 149 | 行かないようにする    | Make an effort not to go      |
| 150 | 行かないでほしい     | Want someone not to go        |
| 151 | 行かなくてもいい     | Need not go                   |
| 152 | 行かなくても       | Even without going            |
| 153 | 行かなくなる       | Stop going                    |
| 154 | 行かなさそう       | Doesn't look like one will go |
| 155 | 行かなかったら      | If one doesn't/didn't go      |

#### **4. て form based**

| #   | Form     | Meaning                           |
| --- | -------- | --------------------------------- |
| 156 | 行って頂く    | Humbly have someone go            |
| 157 | 行って下さる   | Kindly go (honorific)             |
| 158 | 行って下さい   | Please go                         |
| 159 | 行ってちょうだい | Please go (casual)                |
| 160 | 行ってみたい   | Want to try going                 |
| 161 | 行ってみよう   | Let's try going                   |
| 162 | 行ってみた    | Tried going                       |
| 163 | 行ってしまった  | Ended up going                    |
| 164 | 行ってしまいたい | Want to go completely/for good    |
| 165 | 行ってしまいそう | Looks like one might end up going |
| 166 | 行っておいた   | Went in preparation               |
| 167 | 行っとく     | Casual 行っておく                      |
| 168 | 行っといた    | Casual 行っておいた                     |
| 169 | 行っていた    | Was going / had gone              |
| 170 | 行っていない   | Has not gone                      |
| 171 | 行っていなかった | Had not gone                      |
| 172 | 行っていれば   | If one had gone                   |
| 173 | 行ってる     | Casual 行っている                      |
| 174 | 行ってた     | Casual 行っていた                      |
| 175 | 行ってばかりいる | Keeps going                       |
| 176 | 行ってさえいれば | If only one had gone              |
| 177 | 行ってこそ    | Precisely by going                |
| 178 | 行ってみなければ | Unless one tries going            |
| 179 | 行ってもらいたい | Want someone to go                |
| 180 | 行ってもらえない | Cannot get someone to go          |

#### **5. Volitional based**

| #   | Form     | Meaning                        |
| --- | -------- | ------------------------------ |
| 181 | 行こうとする   | Attempt to go                  |
| 182 | 行こうとした   | Attempted to go                |
| 183 | 行こうとしない  | Makes no attempt to go         |
| 184 | 行こうと思う   | Think of going                 |
| 185 | 行こうとしている | About to go / attempting to go |
| 186 | 行こうが     | Regardless of whether one goes |
| 187 | 行こうとも    | Even if one goes               |
| 188 | 行こうにも    | Even if one wants to go        |

## Kansai Japanese (関西弁)

Examples 189–198 cover regional forms. Usage varies across Kansai. For example, NINJAL documents both `行かへんかった` and `行かんかった` as regional equivalents of `行かなかった`. [NINJAL on regional negation](https://kotoba.ninjal.ac.jp/qa/yokuaru/qa-116/)

| #   | Form    | Meaning                     |
| --- | ------- | --------------------------- |
| 189 | 行かへん    | Don't go                    |
| 190 | 行かへんかった | Didn't go                   |
| 191 | 行けへん    | Can't go (varies by region) |
| 192 | 行かなあかん  | Must go                     |
| 193 | 行かんでもええ | Need not go                 |
| 194 | 行ったらあかん | Must not go                 |
| 195 | 行ってもうた  | Ended up going              |
| 196 | 行っとる    | Has gone / is going         |
| 197 | 行きはる    | Honorific                   |
| 198 | 行きなはれ   | Imperative                  |

---

## Classical Japanese (古典日本語)

Examples 199–285 cover classical forms and constructions. The tables also compare selected spellings with their modern uses.

### **1. Classical conjugation bases**

行く belongs to カ行四段活用 in Classical Japanese, the predecessor of modern カ行五段活用.

| 活用形     | Classical | Modern     |
| ------- | --------- | ---------- |
| 未然形     | 行か        | 行か・行こ      |
| 連用形     | 行き        | 行き・行っ（促音便） |
| 終止形     | 行く        | 行く         |
| 連体形     | 行く        | 行く         |
| 已然形／仮定形 | 行け        | 行け         |
| 命令形     | 行け        | 行け         |

The major distinction is that the classical 已然形 expresses an established condition, whereas the modern 仮定形 primarily expresses a hypothetical condition.

The modern verb `行く` uses `行っ` before `て` and `た`, yielding `行って` and `行った`. [NINJAL on the conjugation class of 行く](https://repository.ninjal.ac.jp/record/2871/files/LR-CCG-10-05-01.pdf#page=75)

### **2. Classical auxiliary verbs（助動詞）**

#### **未然形接続**

| #   | Form  | Meaning                                      |
| --- | ----- | -------------------------------------------- |
| 199 | 行かる   | Passive, spontaneous, potential or honorific |
| 200 | 行かす   | Causative or honorific                       |
| 201 | 行かず   | Negative                                     |
| 202 | 行かざり  | Negative continuative                        |
| 203 | 行かざる  | Negative attributive                         |
| 204 | 行かざれ  | Negative realis/imperative                   |
| 205 | 行かむ   | Intention or conjecture                      |
| 206 | 行かん   | Variant of 行かむ                               |
| 207 | 行かめ   | Realis of む                                  |
| 208 | 行かじ   | Negative intention or conjecture             |
| 209 | 行かまし  | Counterfactual intention                     |
| 210 | 行かまほし | Desire to go                                 |
| 211 | 行かば   | If one goes                                  |
| 212 | 行かで   | Without going                                |

#### **連用形接続**

| #   | Form  | Meaning                                 |
| --- | ----- | --------------------------------------- |
| 213 | 行きき   | Directly experienced past               |
| 214 | 行きし   | Past attributive                        |
| 215 | 行きしか  | Past realis                             |
| 216 | 行きけり  | Recollected past or realization         |
| 217 | 行きける  | Attributive of けり                       |
| 218 | 行きけれ  | Realis of けり                            |
| 219 | 行きつ   | Completion                              |
| 220 | 行きてつ  | Inventory example with stacked auxiliaries. Excluded from the productive patterns. |
| 221 | 行きつる  | Completive attributive                  |
| 222 | 行きつれ  | Completive realis                       |
| 223 | 行きぬ   | Completion                              |
| 224 | 行きなば  | If one completes going                  |
| 225 | 行きにけり | Went, with completion and realization   |
| 226 | 行きぬる  | Completive attributive                  |
| 227 | 行きぬれ  | Completive realis                       |
| 228 | 行きたり  | Completion or resultant state           |
| 229 | 行きたる  | Attributive of たり                       |
| 230 | 行きたれ  | Realis of たり                            |
| 231 | 行きたし  | Desire to go                            |
| 232 | 行きたき  | Desiderative attributive                |
| 233 | 行きたく  | Desiderative continuative               |
| 234 | 行きけむ  | Conjecture about the past               |

#### **終止形接続**

| #   | Form   | Meaning                                |
| --- | ------ | -------------------------------------- |
| 235 | 行くらむ   | Conjecture about the present           |
| 236 | 行くらめ   | Realis of らむ                           |
| 237 | 行くべし   | Should, must, can or will go           |
| 238 | 行くべき   | Attributive of べし                      |
| 239 | 行くべく   | Continuative of べし                     |
| 240 | 行くべからず | Must not go                            |
| 241 | 行くまじ   | Should not / probably will not go      |
| 242 | 行くまじき  | Attributive of まじ                      |
| 243 | 行くまじく  | Continuative of まじ                     |
| 244 | 行くめり   | Apparently goes (visual evidence)      |
| 245 | 行くめる   | Attributive of めり                      |
| 246 | 行くなり   | Reportedly goes / sounds like one goes |
| 247 | 行くなる   | Attributive of hearsay なり              |
| 248 | 行くらし   | Apparently goes (inference)            |

#### **已然形接続**

| #   | Form | Meaning                            |
| --- | ---- | ---------------------------------- |
| 249 | 行けり  | Completion or resultant state      |
| 250 | 行ける  | Attributive of completive り        |
| 251 | 行けれ  | Realis of り                        |
| 252 | 行けらむ | Conjecture about a resultant state |
| 253 | 行けば  | Because/when one goes              |
| 254 | 行けど  | Although one goes                  |
| 255 | 行けども | Even though one goes               |

### **3. Classical honorific constructions（敬語）**

| #   | Form    | Meaning                                    |
| --- | ------- | ------------------------------------------ |
| 256 | 行き給ふ    | Honorific                                  |
| 257 | 行き給へり   | Honorific with completion                  |
| 258 | 行き給ひけり  | Honorific past                             |
| 259 | 行き給はず   | Honorific negative                         |
| 260 | 行き給はむ   | Honorific conjecture/intention             |
| 261 | 行き候ふ    | Polite                                     |
| 262 | 行き侍り    | Polite                                     |
| 263 | 行き奉る    | Humble construction, where context permits |
| 264 | 行かせ給ふ   | Causative or elevated honorific            |
| 265 | 行かせ給ひけり | Elevated honorific past                    |

### **4. Classical compound constructions**

| #   | Form      | Meaning                               |
| --- | --------- | ------------------------------------- |
| 266 | 行かざりけり    | Realized one had not gone             |
| 267 | 行かざりき     | Did not go                            |
| 268 | 行かざらむ     | Probably will not go                  |
| 269 | 行かざるべし    | Should not / presumably will not go   |
| 270 | 行かざらまし    | Would not have gone                   |
| 271 | 行きてむ      | Will surely go                        |
| 272 | 行きなむ      | Will surely go                        |
| 273 | 行きぬべし     | Will certainly go                     |
| 274 | 行きつべし     | Can surely go                         |
| 275 | 行きにき      | Went, with completion                 |
| 276 | 行きたりけり    | Had gone                              |
| 277 | 行きたらむ     | Probably has gone                     |
| 278 | 行きたらまし    | Would have gone                       |
| 279 | 行きけるべし    | Must have gone                        |
| 280 | 行かまほしかりけり | Apparently wanted to go               |
| 281 | 行かまほしからず  | Does not desire to go                 |
| 282 | 行くべかりけり   | Should have gone / was destined to go |
| 283 | 行くべからざりけり | Was not permitted to go               |
| 284 | 行かばや      | I wish to go                          |
| 285 | 行かなむ      | I wish someone would go               |

### **5. Classical Japanese can be deceptively ambiguous**

Consider these forms:

| Classical form | Classical meaning      | Modern interpretation               |
| -------------- | ---------------------- | ----------------------------------- |
| 行きぬ            | Went (completion)      | Could be mistaken for negation      |
| 行かぬ            | Does not go            | Does not go                         |
| 行ける            | Has gone (attributive) | Can go                              |
| 行けば            | Because/when one goes  | If one goes                         |
| 行くなり           | Reportedly goes        | Different grammatical constructions |
| 行きなむ           | Will surely go         | Archaic                             |
| 行かなむ           | Wish someone would go  | Archaic                             |

A single vowel can completely change the grammatical meaning.

### **6. Classical conjugation classes**

Classical Japanese has nine verb conjugation classes, compared with modern Japanese's five traditional classes.

| Classical | Example | Modern equivalent |
| --------- | ------- | ----------------- |
| 四段活用      | 書く      | 五段                |
| 上一段活用     | 見る      | 上一段               |
| 下一段活用     | 蹴る      | 五段 (蹴る)           |
| 上二段活用     | 起く      | 上一段 (起きる)         |
| 下二段活用     | 受く      | 下一段 (受ける)         |
| カ行変格活用    | 来       | カ変                |
| サ行変格活用    | す       | サ変                |
| ナ行変格活用    | 死ぬ      | 五段                |
| ラ行変格活用    | あり      | 五段                |


## Modern Japanese — Extensions


### Colloquial contractions (口語・縮約形)

These are especially important because dictionary lookup often struggles with them.
| # | Form | Usage | Expanded form |
| --- | --- | --- | --- |
| 286 | 行ってりゃ | Colloquial contraction | 行っていれば |
| 287 | 行ってなきゃ | Colloquial contraction | 行っていなければ |
| 288 | 行ってなくちゃ | Colloquial contraction | 行っていなくては |
| 289 | 行ってんの | Colloquial contraction | 行っているの |
| 290 | 行ってんだ | Colloquial contraction | 行っているんだ |
| 291 | 行っちゃった | Colloquial contraction | 行ってしまった |
| 292 | 行っちゃえば | Colloquial contraction | 行ってしまえば |
| 293 | 行っちゃいな | Colloquial contraction | 行ってしまいなさい |
| 294 | 行っちゃダメ | Colloquial contraction | 行っては駄目 |
| 295 | 行っとけば | Colloquial contraction | 行っておけば |
| 296 | 行っときゃ | Colloquial contraction | 行っておけば |
| 297 | 行っといて | Colloquial contraction | 行っておいて |
| 298 | 行かにゃ | Colloquial contraction | 行かなければ |
| 299 | 行かなくっちゃ | Colloquial contraction | 行かなくては |
| 300 | 行かなきゃなんない | Colloquial contraction | 行かなければならない |
| 301 | 行きたかない | Colloquial contraction | 行きたくはない |
| 302 | 行きたきゃ | Colloquial contraction | 行きたければ |
| 303 | 行くんじゃねえ | Colloquial contraction | 行くのではない |
| 304 | 食べれる | Colloquial potential (ら抜き) | 食べられる（ら抜き） |
| 305 | 行けれる | Nonstandard potential (れ足す) | 行ける（れ足す言葉） |
| 306 | 行かさせる | Nonstandard causative (さ入れ) | 行かせる（さ入れ言葉） |

The last three should be marked as nonstandard or colloquial rather than standard conjugations.

### Honorific and humble constructions (敬語)

| # | Form | Function |
| --- | --- | --- |
| 307 | お読みになる | 尊敬語 |
| 308 | お読みなさる | 尊敬語 |
| 309 | お読み下さる | 尊敬語 |
| 310 | お読み遊ばす | Elevated honorific |
| 311 | お読みになるよう | Honorific request construction |
| 312 | お読み下さいませ | Polite honorific request |
| 313 | お読みする | 謙譲語 |
| 314 | お読み致す | 謙譲語 |
| 315 | お読み申し上げる | Elevated humble expression |
| 316 | お読み頂く | Humble benefactive |
| 317 | 読ませて頂く | Humble permission |
| 318 | 読んで差し上げる | Humble benefactive |
| 319 | 読み申す | Literary humble expression |
| 320 | 読み給う | Literary honorific |

The general honorific patterns use `お` with native Japanese verbs and `ご` with many Sino-Japanese nouns used with `する`, as in `ご利用になる`. Individual verbs may have their own honorific forms. [Agency for Cultural Affairs on honorific prefixes](https://www.bunka.go.jp/seisaku/kokugo_nihongo/kokugo_shisaku/keigo/chapter4/detail.html)

### Advanced grammatical constructions

| # | Form | Meaning |
| --- | --- | --- |
| 321 | 行く限り | As long as one goes |
| 322 | 行く以上 | Given that one is going |
| 323 | 行くからには | Now that one is going |
| 324 | 行くに当たって | On the occasion of going |
| 325 | 行くに際して | When going |
| 326 | 行くに及ばない | No need to go |
| 327 | 行くには及ばない | Going is unnecessary |
| 328 | 行くまでもない | Not necessary to go |
| 329 | 行くことなく | Without going |
| 330 | 行くことなしに | Without going |
| 331 | 行くよりほかない | No alternative but to go |
| 332 | 行くより仕方がない | No choice but to go |
| 333 | 行くか否か | Whether to go or not |
| 334 | 行くや否や | Immediately upon going |
| 335 | 行くか行かないか | Whether one goes |
| 336 | 行くとも限らない | Not necessarily going |
| 337 | 行ったところで | Even if one went |
| 338 | 行ったとて | Even supposing one went |
| 339 | 行ったにしては | Considering that one went |
| 340 | 行ったものの | Although one went |
| 341 | 行ったきり | Went and has not returned |
| 342 | 行ったまま | Remains in the state of having gone |
| 343 | 行った末に | After going |
| 344 | 行った挙句 | Ultimately, after going |
| 345 | 行った甲斐がある | Going was worthwhile |
| 346 | 気になってならない | Cannot help feeling concerned |
| 347 | 行かないことには | Unless one goes |
| 348 | 行かないでもない | Might go; not entirely unwilling |
| 349 | 行けないことはない | It is not impossible to go |
| 350 | 行けるものなら | If one could possibly go |

Use `〜てならない` with predicates that express an involuntary feeling or impression, as in `気になってならない`.

## Classical Japanese — Additional forms

| # | Form | Function |
| --- | --- | --- |
| 351 | 行かましかば | Counterfactual conditional |
| 352 | 行かませば | Counterfactual conditional |
| 353 | 行かざらば | Negative hypothetical |
| 354 | 行かざれば | Negative established condition |
| 355 | 行かねば | Negative established condition |
| 356 | 行かねど | Negative concessive |
| 357 | 行きしかば | Because/when one went |
| 358 | 行きければ | Because/when one went |
| 359 | 行きけれど | Although one went |
| 360 | 行きぬれば | Because one completed going |
| 361 | 行きつれば | Because one completed going |
| 362 | 行きたれば | Because one has gone |
| 363 | 行くべければ | Because one should go |
| 364 | 行くべからざる | Prohibited, attributive |
| 365 | 行くまじけれ | Negative conjecture, realis |
| 366 | 行かるる | Passive auxiliary, attributive |
| 367 | 行かるれ | Passive auxiliary, realis |
| 368 | 行かれず | Negative passive/potential |
| 369 | 行かする | Causative auxiliary, attributive |
| 370 | 行かすれ | Causative auxiliary, realis |
| 371 | 行きてしがな | Wish to go |
| 372 | 行きにしがな | Wish to go |
| 373 | 行かばこそ | Emphatic hypothetical |
| 374 | 行かしむ | Classical causative（しむ） |
| 375 | 行かむず | Classical intention or conjecture（むず） |

Both auxiliaries attach to the irrealis base `行か`. [Classical causative しむ](https://www.cis.fukuoka-u.ac.jp/~nakanok/lecture/education/education_txt/2020/taishukan/tureduregusa.pdf#page=65) · [Classical auxiliary むず](https://www.try-it.jp/chapters-14469/lessons-14650/)

## Regional Japanese — Beyond Kansai

| # | Form | Region / usage |
| --- | --- | --- |
| 376 | 行かん | Western Japan and elsewhere |
| 377 | 行かんば | Nagasaki and surrounding areas |
| 378 | 行かんといかん | Western Japan |
| 379 | 行かんといけん | Chūgoku and elsewhere |
| 380 | 行かんとよ | Hakata |
| 381 | 行きよる | Western Japan, progressive |
| 382 | 行っとる | Western Japan, aspectual |
| 383 | 行っちょる | Chūgoku / Kyushu |
| 384 | 行っちゃった | Some dialects, honorific usage |
| 385 | 行くべ | Tōhoku / Kantō |
| 386 | 行ぐ | Tōhoku pronunciation |
| 387 | 行かねえ | Eastern colloquial speech |
| 388 | 行かねば | Obligation in certain dialectal contexts |
| 389 | 行きんさい | Chūgoku |
| 390 | 行きゃあ | Nagoya and elsewhere |
| 391 | 行かなんだ | Negative past documented in [Totsukawa, Nara](https://www.vill.totsukawa.lg.jp/bridge/folklore/word/auxiliary-verb/auxiliary-verb6-10/) |

The honorific `行っちゃった` is documented in Hiroshima. The same spelling has a colloquial completion analysis in Modern Japanese. [Hiroshima honorific survey](https://hiroshima.repo.nii.ac.jp/record/2037742/files/ReportJTP_35_1.pdf#page=8)

Nagasaki documents `行かんば` as an obligation form, and `行ぐ` is recorded for the Murayama dialect of Yamagata. [Nagasaki dialect examples](https://www.city.nagasaki.lg.jp/nagazine/jigemon/011001/index.html) · [Murayama verb morphology](https://www.anlp.jp/proceedings/annual_meeting/2007/pdf_dir/E4-7.pdf#page=2)

## Modern Japanese — Additional everyday forms


| # | Example | Pattern | Usage |
| --- | --- | --- | --- |
| 392 | 行かないです | Polite negative | Polite negative in conversation |
| 393 | 行かなかったです | Polite negative past | Polite negative past in conversation. [Polite forms](https://www.irodori.jpf.go.jp/assets/data/pre-intermediate/pdf/ZZ_L09.pdf#page=29) |
| 394 | 行くと | Result conditional | Introduces a regular or expected result, as in `この道をまっすぐ行くと、駅があります`. [Conditional と](https://www.irodori.jpf.go.jp/assets/data/Grammar_all.pdf#page=104) |
| 395 | 行くなら | Hypothetical conditional | “If you're going,” often followed by advice or a suggestion. [Conditional なら](https://www.irodori.jpf.go.jp/assets/data/Grammar_all.pdf#page=169) |
| 396 | 行かないと | Obligation | “I have to go.” The full form is `行かないといけない`. [Obligation with ないと](https://bunpro.jp/grammar_points/%E3%81%AA%E3%81%84%E3%81%A8) |
| 397 | 行きませんか | Invitation | “Would you like to go?” [Invitations](https://www.irodori.jpf.go.jp/assets/data/starter/pdf/X_L12.pdf#page=20) |
| 398 | 行かないでください | Negative request | “Please don’t go.” |
| 399 | 行かせてください | Request for permission | “Please let me go.” [Requests](https://www.irodori.jpf.go.jp/assets/data/resources/Grammar_Worksheets_ZZ.pdf#page=42) |
| 400 | 行ったことがある | Past experience | “I’ve been there before.” [Past experience](https://www.irodori.jpf.go.jp/assets/data/Grammar_all.pdf#page=87) |
| 401 | 行くようになった | Change in habit | “I started going.” |
| 402 | 行けるようになった | Change in ability or circumstances | “I can go now.” [Change in habit or ability](https://www.irodori.jpf.go.jp/assets/data/elementary02/pdf/Z_L17.pdf#page=13) |
| 403 | 行けなかった | Potential negative past | “I couldn’t go.” |
| 404 | 行かせなかった | Causative negative past | “I didn’t let them go” or “I didn’t make them go,” depending on context |
| 405 | 行くんです | Polite explanation | Short form of `行くのです`. Use it to explain why, supply context, or ask for an explanation. |
| 406 | 行くんだ | Plain explanation | Short form of `行くのだ`. The clause can also be past or negative, as in `行ったんだ` and `行かないんだ`. |
| 407 | 行くかもしんない | Possibility | Casual pronunciation of `行くかもしれない` (“I might go”). |
| 408 | 分かんない | Colloquial negative | `分からない` (“I don’t know” or “I don’t understand”) with `ら` pronounced as `ん`. |

The app’s lookup rules derive `行けなかった` and `行かせなかった` by applying negative past endings to the potential and causative stems. [Current lookup rules](src/conjugation.rs)

Explanatory `んです` and `んだ` attach to a plain clause. Use `な` after a noun or な-adjective in the affirmative nonpast, as in `休みなんです` and `静かなんだ`. [Japan Foundation on んです](https://www.irodori.jpf.go.jp/assets/data/elementary01/pdf/Y_L14.pdf#page=21)

`かもしれない` shortens `れ` to `ん`. `分からない` and `変わらない` shorten `ら` to `ん`, giving `分かんない` and `変わんない`. How often this happens varies by word. [Spoken forms guide](https://mainichi-nonbiri.com/tools/casual-japanese/) · [Saitama University study of nasalization](https://sucra.repo.nii.ac.jp/record/18372/files/KY-AA12017560-5401-07.pdf#page=3)

## Negative stems of compound verbs ending in する and ずる

| Dictionary form | Plain negative | Literary negative with ず |
| --- | --- | --- |
| 察する | 察しない | 察せず |
| 論ずる | 論じない | 論ぜず |

The stem depends on the ending that follows it. Some `する` compounds also have a godan-style negative in `さない`, as in `愛さない`. [Conjugation of 察する](https://ja.wiktionary.org/wiki/%E5%AF%9F%E3%81%99%E3%82%8B) · [NINJAL study of variation in サ変 verbs](https://repository.ninjal.ac.jp/record/2069/files/kk_ngkgk_009_01.pdf#page=23)

## Adjectives (イ形容詞・ナ形容詞)

The な-adjective `静か` takes `な` before a noun. In predicate position, it uses the same plain and polite endings as nouns. [Plain and polite adjective forms](https://www.irodori.jpf.go.jp/assets/data/pre-intermediate/pdf/ZZ_L09.pdf#page=29)

| Form | い-adjective (`高い`) | な-adjective (`静か`) |
| --- | --- | --- |
| Attributive | 高い山 | 静かな町 |
| Plain nonpast | 高い | 静かだ |
| Plain past | 高かった | 静かだった |
| Plain negative | 高くない | 静かじゃない |
| Plain negative past | 高くなかった | 静かじゃなかった |
| Polite nonpast | 高いです | 静かです |
| Polite past | 高かったです | 静かでした |
| Polite negative | 高くないです・高くありません | 静かじゃないです・静かじゃありません |
| Polite negative past | 高くなかったです・高くありませんでした | 静かじゃなかったです・静かじゃありませんでした |
| Connective | 高くて | 静かで |
| Conditional with なら | 高いなら | 静かなら |
| Conditional with たら | 高かったら | 静かだったら |
| Adverbial | 高く | 静かに |
| Change of state | 高くなる | 静かになる |

Both adjective classes can connect clauses, express conditions, and combine with `なる` to describe a change. [Connective forms](https://www.irodori.jpf.go.jp/assets/data/Grammar_all.pdf#page=80) · [Conditional なら](https://www.irodori.jpf.go.jp/assets/data/Grammar_all.pdf#page=169) · [Changes of state](https://www.irodori.jpf.go.jp/assets/data/elementary02/pdf/Z_L17.pdf#page=13)
