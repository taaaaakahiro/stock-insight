-- 会社概要（株主優待・報告セグメントの売上構成）を最新の有報の行に保持する
ALTER TABLE edinet_docs ADD COLUMN shareholder_benefit_status TEXT;
ALTER TABLE edinet_docs ADD COLUMN shareholder_benefit_text TEXT;
ALTER TABLE edinet_docs ADD COLUMN segments_json TEXT CHECK(segments_json IS NULL OR json_valid(segments_json));
ALTER TABLE edinet_docs ADD COLUMN company_profile_version INTEGER;
