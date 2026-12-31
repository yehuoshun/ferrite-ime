# 词库格式与候选排序

本文记录内置基础词库的来源、许可证、生成方式，以及用户自定义词库的格式、加载规则和排序口径。

## 数据源与许可证

内置词库 `crates/ferrite-core/assets/base_dictionary.tsv` 由三个 MIT 许可的上游数据源组合生成，许可证原文保存在 `crates/ferrite-core/assets/licenses/`：

| 数据源 | 用途 | 许可证文件 |
|---|---|---|
| [mozillazg/pinyin-data](https://github.com/mozillazg/pinyin-data) | 单字读音（带声调） | `pinyin-data-LICENSE.txt` |
| [mozillazg/phrase-pinyin-data](https://github.com/mozillazg/phrase-pinyin-data)（`large_pinyin.txt`） | 词组拼音（带声调） | `phrase-pinyin-data-LICENSE.txt` |
| [fxsjy/jieba](https://github.com/fxsjy/jieba)（`dict.txt`） | 单字/词组词频权重 | `jieba-LICENSE.txt` |

生成资产统计：142,872 行（99,973 个拼音键；9,603 个单字条目、133,269 个词组条目），文件约 2.99 MB，sha256 为 `17b046b66850242d4e8f3868ef41c03d102e24397ac8718bc2a5cda2a7ead07f`。资产随 crate 以 `include_str!` 编进二进制，运行时不访问网络。

当前项目自身许可证尚未确定；基础词库按上述 MIT 条款随项目分发，相关许可证文件随资产一起入库。

## 生成方式

生成脚本为 `scripts/gen_dictionary.py`，输入为下载到本地的三份数据源文件（`pinyin-data-char.txt`、`large_pinyin.txt`、`jieba-dict.txt`）：

```text
python scripts/gen_dictionary.py --source-dir <dir> --output crates/ferrite-core/assets/base_dictionary.tsv
```

脚本规则：

- 拼音统一去声调、转小写，只保留 ASCII 字母；词组键由各字读音直接拼接。
- 只保留读音和词频都非零、且全为 CJK 统一汉字（`U+4E00..U+9FFF`）的词条；词频来自 jieba，同词取首次出现的正整数。
- 每个拼音键最多保留 32 个单字、16 个词组，按 `weight` 降序、同权重按词条字典序排序。
- 重新生成后与仓库资产 diff 为空即可复现；替换资产前先核对脚本规则未变。

## 格式

内置资产与用户词库共用同一 TSV 格式：`pinyin<TAB>word<TAB>weight`，UTF-8，LF。

- `pinyin`：1–64 字节小写 ASCII 字母（无调全拼）。
- `word`：1–32 个字符，不允许控制字符或空白。
- `weight`：0–1,000,000,000 的非负整数（jieba 词频）。
- 空行和 `#` 开头的注释行忽略；首行可带 UTF-8 BOM。
- 文件缺失按空词库处理；文件超过 4 MiB、单次解析超过 200,000 条或任一行不合法时返回错误，不会静默跳过非法行。

## 加载与合并

- `Dictionary::with_defaults()` 解析内置资产并缓存为进程级默认词库。
- `Dictionary::with_defaults_and_optional_file(path)` 先加载内置词库，再合并用户词库；用户词库可新增词条，也可用更高权重覆盖内置同拼音同词的权重（相同或更低权重保留原值）。
- `Dictionary::new()` + `insert(pinyin, words)` 用于测试和嵌入式构造，按插入顺序决定优先级（权重为 `-index`）。
- 同一词典内同拼音同词重复出现时取较高权重。
- 运行时在 `ferrite-tsf-host::HostRuntime` 中加载：配置键 `dictionary_file` 指定用户词库路径（默认 `dictionary.tsv`，相对路径相对数据目录、绝对路径原样使用）；文件不存在视为无自定义词库，加载失败默认阻止激活，`HostRuntime::load_or_default` 则回退内置词库并记录 warning。

## 排序与学习

- 候选取词优先级由 `ferrite-core::Engine` 统一决定：先比用户学习频次（高者在前），再比词典权重（高者在前），仍相同则保持词典原有顺序（内置资产中同权重条目已按词条字典序排列）；TSF 层只消费 `CandidateItem` 快照，不复制排序逻辑。
- 输入组合串严格按 `ferrite-core` 大小写归一化（见 `core-input-boundary.md`）；当前仅做整串全拼精确匹配，不包含前缀匹配、简拼、模糊音或分词。

## 验证

- 单元测试位于 `crates/ferrite-core/src/dictionary/tests.rs`，覆盖真实词条（`beijing` → 北京/背景/北境/背静）、用户词库合并覆盖、格式错误与大小/条数限额。
- 宿主运行时测试覆盖 `dictionary_file` 配置加载与损坏回退；`tsf-e2e.yml` 在真实宿主中断言 `beijing`（北京/背景）与 `zhongguo`（中国）提交结果。
