#!/usr/bin/env python3
"""生成联调用的虚构测试数据（docs/testdata/）。全部人名、工号、手机号均为编造。

需要：pip install cryptography openpyxl
口令与盐只用于这份虚构数据，不是任何真实系统的密钥。
"""
import base64
import hashlib
import json
import pathlib

from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from openpyxl import Workbook

OUT = pathlib.Path(__file__).resolve().parent.parent / "docs" / "testdata"
DEMO_PASSPHRASE = "demo-legacy-2026"  # redline-ok: 虚构测试数据口令
SALT = b"demo-salt-000001"
KEY = hashlib.pbkdf2_hmac("sha256", DEMO_PASSPHRASE.encode(), SALT, 100_000, 32)

SURNAMES = "赵钱孙李周吴郑王冯陈褚卫蒋沈韩杨朱秦尤许"
GIVEN = ["伟", "芳", "娜", "敏", "静", "磊", "强", "洋", "艳", "勇", "军", "杰"]
DEPTS = ["研发部", "市场部", "财务部", "人事部", "运营部", "客服部"]


def person(i: int) -> tuple[str, str, str, str]:
    name = f"测试{SURNAMES[i % len(SURNAMES)]}{GIVEN[(i * 7) % len(GIVEN)]}"
    return f"T{i:04d}", name, DEPTS[i % len(DEPTS)], f"13800{i:06d}"


def encrypt(phone: str, i: int) -> str:
    nonce = i.to_bytes(12, "big")  # 固定 nonce 仅为让输出可复现；只用于虚构数据
    return base64.b64encode(nonce + AESGCM(KEY).encrypt(nonce, phone.encode(), None)).decode()


def legacy_backup() -> dict:
    prizes = [("一等奖", 3, 2), ("二等奖", 10, 8), ("三等奖", 30, 30), ("阳光普照奖", 100, 100)]
    participants = []
    for i in range(1, 201):
        staff, name, dept, phone = person(i)
        participants.append({
            "id": i, "name": name, "employeeId": staff, "department": dept,
            "weight": 1 + (i % 3 == 0), "tags": ["新人"] if i % 10 == 0 else [],
            "participantType": "external" if i > 190 else "internal",
            "phone": encrypt(phone, i), "isBanned": i == 200,
            "excludedPrizeIds": [1] if i == 199 else [],
        })
    records = []
    for n, (i, prize) in enumerate([(5, 1), (11, 2), (23, 2)], start=1):
        records.append({
            "prizeId": prize, "prizeName": prizes[prize - 1][0], "employeeId": person(i)[0],
            "drawTime": 1_767_000_000_000 + n, "operator": "admin", "claimCode": f"DEMO{n:04d}",
            "claimed": n == 1, "claimedAt": 1_767_000_100_000 if n == 1 else None,
            "claim_operator": "财务" if n == 1 else None, "sysStatus": 0,
        })
    return {
        "meta": {"salt": base64.b64encode(SALT).decode()},
        "tables": {
            "prizes": [{"id": k, "name": p, "count": c, "remaining": r}
                       for k, (p, c, r) in enumerate(prizes, start=1)],
            "participants": participants,
            "records": records,
        },
    }


def roster_xlsx(path: pathlib.Path, rows: list[list[str]]) -> None:
    wb = Workbook()
    ws = wb.active
    ws.title = "名单"
    ws.append(["工号", "姓名", "部门", "手机号", "权重", "标签"])
    for row in rows:
        ws.append(row)
    wb.save(path)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "legacy-v1.4.1-demo.json").write_text(
        json.dumps(legacy_backup(), ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    ok = [[*person(i), "1", ""] for i in range(1001, 1301)]
    roster_xlsx(OUT / "roster-300.xlsx", ok)
    bad = [
        ["T9001", "测试正常", "研发部", "13800009001", "1", ""],
        ["", "缺工号", "研发部", "", "1", ""],
        ["T9003", "", "研发部", "", "1", ""],
        ["T9004", "手机号太短", "研发部", "12345", "1", ""],
        ["T9005", "手机号含字母", "研发部", "1380000abcd", "1", ""],
        ["T9006", "<script>", "研发部", "", "1", ""],
        ["T9 007", "工号含空格", "研发部", "", "1", ""],
        ["T9008", "权重超范围", "研发部", "", "99", ""],
        ["T9001", "工号重复", "研发部", "", "1", ""],
    ]
    roster_xlsx(OUT / "roster-errors.xlsx", bad)


if __name__ == "__main__":
    main()
