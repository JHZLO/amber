// 할 일 / 리포트 높이 손잡이 — 끄는 값이 두 카드의 최소 높이를 넘지 않게 고정한다.

import { describe, expect, it } from "vitest";
import { CARD_MIN, clampSplit } from "./useStackSplit";

describe("clampSplit", () => {
  it("커서가 움직인 만큼 할 일 카드가 커지고 줄어든다", () => {
    expect(clampSplit(300, 40, 200)).toBe(340);
    expect(clampSplit(300, -60, 200)).toBe(240);
  });

  it("리포트가 내줄 수 있는 만큼만 커진다 — 리포트가 최소 높이 아래로 눌리지 않는다", () => {
    expect(clampSplit(300, 500, 200)).toBe(500);
  });

  it("할 일 카드는 최소 높이 아래로 줄지 않는다", () => {
    expect(clampSplit(300, -500, 200)).toBe(CARD_MIN);
  });

  it("리포트가 이미 최소 높이면 더 커지지 않고, 줄이는 쪽은 그대로 된다", () => {
    expect(clampSplit(300, 50, -20)).toBe(300);
    expect(clampSplit(300, -50, -20)).toBe(250);
  });

  it("접혀서 보이는 높이가 최소보다 작아도 최소에서 시작한다", () => {
    expect(clampSplit(90, 0, 300)).toBe(CARD_MIN);
  });
});
