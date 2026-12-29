# 21 会社概要・株主優待・売上構成（設計）

銘柄詳細に、最新の有価証券報告書を出典とする会社概要・株主優待・売上構成を表示する設計。対象は株式（`kind=stock`）だけとし、REIT・ETFでは表示しない。

## 目的と方針

- 銘柄を開いたときに、その会社が何の事業をしているか、売上がどの報告セグメントに分かれるか、株主優待があるかを1か所で確認できるようにする。
- 出典はEDINETの有価証券報告書に限定する。外部サイトのスクレイピングや、出典の曖昧な優待一覧データは使わない。
- 初版ではAI要約を使わない。投資判断に関わる情報を生成文で誤って伝えないため、機械抽出した本文抜粋と構造化した数値だけを表示する。
- 判別できない値は `unknown` / `null` とし、ゼロ・なし・単一セグメントとみなさない。

## 画面

銘柄詳細のヘッダー直下、配当方針の前に「会社概要」を置く。配当方針と同じく、出典の期末・提出日を併記する。

### 企業説明

- 有報の「事業の内容」から整形済みの本文を、段落と事業名の区切りが分かるように表示する。見出し（例: `3【事業の内容】`）は独立した行、改行で区切られた本文は行ごとの段落、`………………` などの点線で本文へつながれた事業名は事業名と本文を分けて表示する。句点に続いて点線付きの事業名が現れる場合は、その事業名から新しい行に分ける。事業名を伴わない複数文の段落は1つの段落のままとする。改行を持たない保存済み本文も、表示時だけ句点（`。`）と点線の区切りで行に分ける。表示時の整形は空白と改行だけにとどめ、語句の追加・削除・言い換えはしない。初期表示は先頭480文字までとし、「すべて表示」で保存済みの先頭3,000文字まで開く。
- 「事業の内容」が取り込めていない場合は「有価証券報告書の事業内容をまだ取り込んでいません」と表示する。
- 初版ではAIによる要約・翻案を行わない。後続で追加する場合も、原文抜粋と出典を同じ画面に残す。

### 売上構成

- 有報のセグメント情報から、当期の報告セグメントごとの外部顧客への売上高を表で表示する。行は外部顧客への売上高の大きい順とし、「その他」は末尾に置く。
- 列は `セグメント`・`外部顧客への売上高`・`構成比`・`セグメント利益` とする。セグメント利益は会社によって利益段階が異なるため、利益段階が分かる場合だけ補足し、銘柄間の比較には使わない。
- 構成比は、表示している外部顧客への売上高の合計を分母にする。財務諸表計上額と一致しない場合は、分母がセグメント開示の合計であることを注記する。
- 報告セグメントと「その他」は表示し、報告セグメント計・調整額・連結財務諸表計上額の行は構成比の行に含めない。セグメント間の内部売上高・振替高は構成比に使わない。
- 単一セグメントの会社、XBRLのディメンションで値が記入されていない書類、セグメント名を解決できない書類では表を出さず、理由を表示する。理由は `not_tagged`（数値が記入されていない）、`single_segment`（単一セグメント）、`missing_labels`（セグメント名を解決できない）、`unsupported_standard`（米国基準は対象外）、`fetch_failed`（取得に失敗した可能性）、`unreadable`（XBRLを読めない）を区別できる文言にする。企業説明の表示は継続する。

### 株主優待

- 有報の「提出会社の株式事務の概要」にある「株主に対する特典」欄から、有無と内容を表示する。
- 状態は3値とする。
  - `present`: 特典欄を特定でき、優待を授ける旨の肯定的な記述または具体的な特典内容を判断できる
  - `none`: 特典欄を特定でき、内容が「該当事項はありません」「なし」等の否定文だけで構成される
  - `unknown`: 特典欄を特定できない、または否定・肯定のどちらとも判断できない
- 内容はHTMLを画面へ埋め込まず、表の行・セルを空白と改行へ変換したプレーンテキストで表示する。改行を持つ本文はその行構造を保持し、改行を持たない旧版の保存済み本文は表示時だけ、句点・番号付き見出し・箇条書き記号・注記・株数条件と特典内容の境目で行に分ける。表示時の整形は空白と改行だけにとどめ、語句の追加・削除・言い換えはしない。初期表示は1,200文字までとし、長い場合は原文PDFへの導線を示す。`present` は「あり」として内容を表示し、`none` は「なし」、`unknown` は「有報の特典欄から判定できません」と表示する。再抽出が済んでおらずnullの場合は「株主優待をまだ取り込んでいません」と表示し、判定不能と区別する。
- 最新有報提出後の新設・変更・廃止は初版では反映されない。画面に「最新の有価証券報告書時点」と明示し、投資判断前に適時開示・会社IRを確認する注記を出す。

## 抽出仕様

### 企業説明の抽出

既存の `sync-edinet` が type=5 CSV から抜く `DescriptionOfBusiness…TextBlock` を使う。D1 `edinet_docs.business_text` に保存済みの先頭3,000文字をそのまま利用し、追加の外部取得は行わない。企業説明に限り、抽出時はtype=5の文章に含まれる改行と、HTMLの段落・改行・表の行を示すタグを改行へ変換して保存する。それ以外のタグの境界は従来どおり空白として扱い、空白は1つにそろえ、空行は残さない。配当方針など他の文章項目は判定しやすさを優先し、従来どおり空白へ平坦化する。改行を持たない既存データの再取得は必須とせず、画面側の表示整形で読みやすくする。

### 株主優待の抽出

1. 売上構成のために取得する type=1 XBRL 一式の本文iXBRLから、`OverviewOfOperationalProceduresForSharesTextBlock` を抜く。EDINETの type=5 CSV は表のタグが失われ、セルの文字がつながるため、株主優待の表構造の正本には使わない。
2. 「提出会社の株式事務の概要」は表なので、HTML全体を平坦化せず表の行構造を見る。最初のセルまたは行頭の項目名が `株主に対する特典` の行を特典欄とし、その行の残りのセルと行内のネストした表を本文にする。表のセル境界は空白、行境界は改行に変換する。
3. type=1で特典欄を特定できない場合は、type=5 CSVの `OverviewOfOperationalProceduresForSharesTextBlock` を fallback に使う。type=5由来の本文は行構造を持たないことがあるため、そのまま保存し、画面側の表示整形で読みやすくする。表構造を特定できない場合だけ、平坦化した本文で `株主に対する特典` の見出しから次の項目名・注記または末尾までを拾う。この fallback で否定・肯定を判断できない場合は `unknown` とする。特典欄が画像だけの場合もOCRはせず `unknown` とする。
4. 特典欄が否定文だけで構成される場合だけ `none`、「贈呈」「進呈」「交付」「付与」「利用できる」「対象とする」などの授予表現、または基準日・株数と特典内容の組み合わせが読める場合は `present` とする。否定表現と特典らしい語が混在し、肯定か否定か判断できない場合は `unknown` とする。制度の廃止・終了が完了したと読める文章では、過去の実績を示す授予表現を現行制度とみなさない。廃止後に後継制度の授予が読める場合は `present`、過去の実績だけなら `none`、現行か過去か区別できない場合は `unknown` とする。現在実施していない否定文に過去の実績だけが併記される場合も `none` とする。
5. プレーンテキスト化したあと、全角英数字の半角化と空白整理は既存の事業内容と同じ規則を使う。ただし表の行境界の改行は空白へつぶさない。抽出文字数はD1に最大2,000文字まで保存する。それより長い内容は切り詰め、全文は有報PDFで確認する。

### 売上構成の抽出

セグメント情報は数値の単位を誤らないよう、HTML表の見た目ではなくXBRLの値を正とする。type=5 CSV の項目名や表示順だけに依存せず、有報の type=1 XBRL 一式からコンテキスト・値・ラベルを読む。インスタンスは `XBRL/PublicDoc` の `jpcrp030000-asr-*.xbrl` とし、監査報告書のインスタンスは読まない。実装ではXBRL接頭辞の文字列ではなく、名前空間URIが指すタクソノミ系統（`jpcrp`・`jpigp`・`jppfs`・`jpdei`）とローカル名で要素を照合する。名前空間URIに含まれるタクソノミの版日付には依存しない。

1. type=1 のXBRLインスタンスで、`jpdei_cor:AccountingStandardsDEI` を読み、会計基準が `US GAAP` の書類は `unsupported_standard` とする。会計基準が `Japan GAAP` / `IFRS` でない、または読めない書類では売上構成を `unreadable` とする。
2. `jpdei_cor:CurrentFiscalYearStartDateDEI` と `jpdei_cor:CurrentFiscalYearEndDateDEI`（期末がない書類では `jpdei_cor:CurrentPeriodEndDateDEI`）を読み、開始日・終了日が一致する duration コンテキストを当期とする。コンテキストIDの接頭辞には依存しない。このうち `jpcrp_cor:OperatingSegmentsAxis` のメンバーをちょうど1つだけ持つものを探す。`jppfs_cor:ConsolidatedOrNonConsolidatedAxis` 以外の次元を併せ持つコンテキストはセグメント合計ではなく内訳の可能性があるため、売上構成には使わない。
3. `jppfs_cor:ConsolidatedOrNonConsolidatedAxis` に `jppfs_cor:NonConsolidatedMember` を持つコンテキストは個別とみなす。`jpdei_cor:WhetherConsolidatedFinancialStatementsArePreparedDEI` が false の書類では、その次元を持たないセグメント値も個別とみなす。それ以外は連結候補とし、連結候補に外部顧客への売上高が1件でもある場合は連結だけを使う。連結候補に1件もない場合に限り、個別のセグメント値を使う。同じセグメントメンバーが複数コンテキストに重複して現れた場合は足し合わせず、読めた数値が一致するときだけその値を使う。値が競合する項目は欠損（null）とする。
4. 外部顧客への売上高は、1セグメント内で次の優先順位の最初に数値が読めた要素を使う。提出者拡張要素は名前空間を問わず要素名末尾で照合する。
   1. `jpcrp_cor:RevenuesFromExternalCustomers`
   2. `jpigp_cor:RevenueFromExternalCustomersIFRS`
   3. `jpigp_cor:SalesToExternalCustomersIFRS`
   4. 提出者拡張の `OperatingRevenueFromExternalCustomersIFRS`
   5. 提出者拡張の `SalesAndFinancialServicesRevenueToCustomersIFRS`
5. 数値はfactの `unitRef` が指すunitのmeasureが `iso4217:JPY` のものだけを使い、fact本文を円として読む（unitのID文字列ではなくmeasureで判定する）。`decimals="-6"` は百万円単位への丸めの精度を示すだけなので、1,000,000倍も1,000,000分の1もしない。円でない値、数値として読めない値は欠損とする。外部顧客への売上高が読めないセグメントは構成比へ入れず、金額をnullで表示する。総売上高と内部売上高から差し引いた推定値は使わない。全セグメントで外部顧客への売上高が読めない書類は `not_tagged` とする。優先順位にない `RevenueFromExternalCustomers2IFRS` などの要素は、実在書類での使用状況を確認してから追加する。構成比の分母は、`other` を合算した最終的な表の行のうち金額が確定している外部顧客売上高の合計とする。分母が0のときは `revenue_ratio` をnullとし、金額だけ表示する。
6. セグメント利益は、売上と同じセグメントのコンテキストで、次の優先順位の最初に数値が読めた要素を使い、利益段階をJSONに残す。欠損はnullとする。業種別財務諸表の収益要素（例: 保険の `OperatingIncomeINS`、銀行の `OrdinaryIncomeBNK`）は利益と混同しない。
   - 営業利益: `jppfs_cor:OperatingIncome`、`jpigp_cor:OperatingProfitLossIFRS`
   - セグメント利益: `jpigp_cor:SegmentProfitLossIFRS`
   - 経常利益: `jppfs_cor:OrdinaryIncome`
   - 税引前利益: `jppfs_cor:IncomeBeforeIncomeTaxes`、`jpigp_cor:ProfitLossBeforeTaxIFRS`
7. 会社独自メンバーのセグメント名は、type=1 に含まれる提出者拡張タクソノミの日本語標準ラベル（label role、`xml:lang="ja"`）から解決する。`segment` に分類するメンバーの標準ラベルが1つでも欠ける場合は売上構成全体を `missing_labels` とし、英語ラベルや要素名を表示名に使わない。標準メンバーのうち画面に表示するのは `other` だけなので、EDINET標準タクソノミを追加取得せず表示名を「その他」に固定する。`other` に分類した会社独自メンバーもラベルがなければ「その他」と表示する。
8. 会社独自メンバーは原則 `segment` とする。標準ディメンションメンバーは日本基準・IFRSとも `jpcrp_cor` 側のメンバーで表される。ただしローカル名が `Other` または `AllOther` で始まるもの（過去書類の `Otehr` 表記を含む）は `other`、ローカル名が `Eliminat`・`Reconcil`・`Adjustment`・`Corporate`・`Unallocated` を含み `ReportableSegment` を含まないものは調整額として除外する。標準メンバーの `OtherReportableSegmentsMember`・`OperatingSegmentsNotIncludedInReportableSegmentsAndOtherRevenueGeneratingBusinessActivitiesMember`・`OtherOperatingSegmentsAxisMember` は `other` とする。標準メンバーの `EntityTotalMember`・`TotalOfReportableSegmentsAndOthersMember`・`ReportableSegmentsMember`・`ReconcilingItemsMember`・`UnallocatedAmountsAndEliminationMember`・`CorporateSharedMember`、および提出者拡張の報告セグメント計・総計・調整額・財務諸表計上額は保存しない。`other` に分類したメンバーが複数ある場合は1行に合算し、一部のメンバーの金額が欠けている項目は0とみなさずnullとする。利益段階が混在するときは `profit`・`profit_basis` をnullとする。
9. `jpcrp_cor:DescriptionOfFactThatCompanysBusinessComprisesSingleSegment` または `jpigp_cor:DescriptionOfFactThatCompanysBusinessComprisesSingleSegmentIFRS` に値があり、セグメント値がない書類は `single_segment` とする。対象となるディメンション値が1件もない書類は `not_tagged` とする。
10. type=1 の追加取得やラベル解決に失敗しても、配当方針・事業内容・株主優待の保存は成功扱いとし、売上構成だけ `unavailable_reason` を残す。

初回実装で扱う会計基準は日本基準とIFRSとし、米国基準は `unsupported_standard` として表示する。扱うのは事業セグメント（報告セグメント）だけとし、製品・サービスごとの情報、地域ごとの情報は対象外とする。

## 保存

`edinet_docs` は有報・半期報告書ごとの最新行を持つ既存テーブルなので、この機能の抽出結果も同じ行に持つ。物理定義は実装時のマイグレーションを正本とする。

| 論理項目 | 内容 |
|---|---|
| `shareholder_benefit_status` | `present` / `none` / `unknown`。未抽出はNULL |
| `shareholder_benefit_text` | 特典欄のプレーンテキスト（最大2,000文字） |
| `segments_json` | 売上構成のJSON。`scope`、`revenue_basis`、`rows`、`unavailable_reason` を持つ |
| `company_profile_version` | 株主優待・売上構成の抽出ルールの版。整数 `1` はtype=5 CSV由来の株主優待抽出、現在版は整数 `2` とし、株主優待をtype=1 iXBRLから抽出する。これらのルール変更時に増やして再抽出対象を判定する。企業説明の改行保持は画面側が改行のない保存済み本文にも対応するため、この版の対象外とする |

`segments_json` の行は少なくとも `name`、`type`、`revenue`、`revenue_ratio`、`profit`、`profit_basis` を持つ。金額は円、比率は小数で保存する。`type` は `segment` / `other` とし、合計・調整額は保存しない。`profit_basis` は `operating_income` / `segment_profit` / `ordinary_income` / `profit_before_tax` とし、利益がない行ではnullとする。`unavailable_reason` がある場合は `rows` を空配列とし、`scope` は判明しているときだけ `consolidated` / `non_consolidated`、判明しないときはnullとする。`revenue_basis` は抽出対象が外部顧客売上に固定なので `external_customers` とする。

企業説明は既存の `business_text` を使い、重複して保存しない。R2には既存どおり抽出元の文章JSONを残し、監査用の `shareholder_benefit`（状態・本文）と `segments`（行・利用不可理由）も同じJSONに含める。API WorkerはD1だけを読む。

## API

`GET /api/stocks/:code` の応答に `company_profile` を追加する。既存フィールドの意味・単位・キャッシュは変えない。対象銘柄が株式でない、または有報を未取得の場合は `null` を返す。有報があるが会社概要の再抽出が済んでいない場合でも、保存済みの `business_text` は返し、未抽出の `shareholder_benefit`・`segments` はnullとする。

```json
{
  "company_profile": {
    "source": {
      "doc_id": "S100AAAA",
      "submitted": "2026-06-20",
      "period_end": "2026-03-31"
    },
    "business_text": "当社グループは…",
    "shareholder_benefit": {
      "status": "present",
      "text": "毎年3月末日現在の…"
    },
    "segments": {
      "scope": "consolidated",
      "revenue_basis": "external_customers",
      "rows": [
        {
          "name": "国内事業",
          "type": "segment",
          "revenue": 1000000000,
          "revenue_ratio": 0.62,
          "profit": 120000000,
          "profit_basis": "operating_income"
        }
      ],
      "unavailable_reason": null
    }
  }
}
```

`business_text`・`shareholder_benefit`・`segments` は未取得または未抽出ならnullとする。`scope` は `consolidated` / `non_consolidated` / null。`unavailable_reason` は `not_tagged`、`single_segment`、`missing_labels`、`unsupported_standard`、`fetch_failed`、`unreadable` を想定し、この値がある場合の `rows` は空配列とする。APIは詳細な解析失敗理由や内部パスを返さない。

## バッチと移行

- 通常の `sync-edinet` で新しい有報を取り込むとき、銘柄マスタで `kind=stock` の書類だけ、配当方針・事業内容と同じタイミングで株主優待と売上構成も抽出する。REIT・ETFの行には会社概要を保存しない。配当方針・事業内容・配当内訳・会社概要のいずれの再取得でも、type=1 XBRLの取得に失敗したときは保存済みの売上構成JSONを失敗結果で上書きしない。この場合も `company_profile_version` はNULLに戻し、次回の会社概要再取得対象に残す。
- 既存の有報は値がNULLのままなので、マイグレーション適用後に一度だけ再取得する。抽出版を上げたときも、`company_profile_version` がNULLまたは旧版の有報と `fetch_failed` の有報を `sync-edinet --refetch-company-profile` / workflow入力 `refetch_company_profile` で再取得し、時間切れの場合は次回続きを処理する。CLI・workflowへ追加するときは[バッチ運用](13_batch_operations.md)と整合チェックの対象も同時に更新する。
- type=1 XBRL の追加取得は、有報だけに限定する。半期報告書では売上構成を更新しない。EDINETの呼び出し間隔は既存のレート制御に従う。
- 株主優待・企業説明の抽出は type=5 CSV が読めた時点で保存し、type=1 の失敗で巻き戻さない。type=1が読めるときは株主優待をtype=1で再抽出し、type=5の平坦化した本文より優先する。
- `company_profile_version` は、株主優待と売上構成の抽出が最終状態まで終わったときだけ現在版へ進める。企業説明の本文整形には使わない。`not_tagged`・`single_segment`・`missing_labels`・`unsupported_standard`・`unreadable` はその版の最終状態とし、`fetch_failed` は通信障害の可能性があるため版を進めず、後続の再取得実行の対象に残す。

## 非機能要件

- 性能: 銘柄詳細APIでは追加で1行だけ読む。共有キャッシュの対象は変えず、既存の `private, max-age=300` を使う。企業説明の行分割はAPI応答済みの最大3,000文字、株主優待の表示整形は最大2,000文字に対するクライアント側の文字列処理で、追加の通信・クエリを発生させない。EDINETの通常取得では株式の新しい有報1件につき type=5 と type=1 の2回を呼び、既存のレート制御を呼び出しごとに適用する。バッチの初回再取得は時間制限付きで分割継続する。
- セキュリティ: 新しい秘密情報は不要。HTMLをそのまま画面へ描画せず、プレーンテキスト化した値だけを返す。
- 可用性: EDINET type=1 の障害が配当方針・企業説明・株主優待の更新を止めない。抽出に失敗した項目だけunknownまたはnullにする。
- 正確性: 「なし」と確認できた場合と、未確認・読み取り失敗を区別する。AI生成文を事実として表示しない。
- 鮮度: 有報は年1回の更新なので、株主優待は期中の変更を反映しない旨を画面に表示する。適時開示の変更通知を取り込むかは後続検討とする。

## 検証

実装時はGherkinのE2Eシナリオを追加する。

```gherkin
Feature: 銘柄詳細の会社概要
  Scenario: 事業内容と売上構成と株主優待を表示する
    Given 最新有報に事業内容・セグメント情報・株主に対する特典がある株式会社がある
    When ユーザーが銘柄詳細を開く
    Then 企業説明・外部顧客売上高の構成比・株主優待の内容と出典日が表示される

  Scenario: 企業説明を段落と事業名の区切りで表示する
    Given 最新有報の事業内容に見出し・改行・点線で示された事業名がある株式会社がある
    When ユーザーが銘柄詳細を開く
    Then 企業説明は原文の語句を変えず、見出し・段落・事業名と本文の区切りが分かる表示になる

  Scenario: 株主優待がないと明示されている
    Given 最新有報の特典欄に「該当事項はありません」とある株式会社がある
    When ユーザーが銘柄詳細を開く
    Then 株主優待は「なし」と表示される

  Scenario: 単一セグメントでは売上構成表を出さない
    Given 最新有報がセグメント情報の記載省略を示す株式会社がある
    When ユーザーが銘柄詳細を開く
    Then 売上構成は理由つきの空状態になり、企業説明と株主優待は表示される
```

加えて、合成CSV・合成XBRLによる抽出テスト（日本基準・IFRS・連結/個別・会社独自メンバー・表つき特典欄・否定文・欠損・事業内容の改行保持）と、API JSON・画面表示のテスト（改行あり本文と改行のない保存済み本文の両方）を行う。株主優待は、type=1 iXBRLのネストした表が行単位になること、type=5由来の平坦化した本文でも株数条件・箇条書き・注記の区切りが分かることを確認する。Featureファイルは `fixtures/company_profile.feature` に置き、実行側テストを追加するときはCIと[開発・検証](14_development_and_testing.md)へ同じコマンドを記載する。

## 実装前に確認すること

- 実在する有報で、type=1 XBRL のインスタンス値が円の数値として読めること、会社独自セグメントメンバーの日本語ラベルを十分な割合で解決できることを、複数業種・日本基準/IFRSで確認する。あわせて「株主に対する特典」欄がテキスト表で入っている割合を確認し、画像だけの書類が多い場合はOCRを後続範囲とするか、株主優待を初版から外すかを判断する。
- 解決率が低い場合は、売上構成を初版の範囲から外し、企業説明と株主優待を先に導入するかを判断する。
- 株主優待の期中変更まで扱う場合は、TDnetアドオンの開示PDF取得と24時間ルールを別仕様として設計する。
