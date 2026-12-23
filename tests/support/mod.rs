//! Shared by the test files: the example file of the kernel design and the texts made from it.
//! Each test file uses some of these, so an unused one is not a fault.
#![allow(dead_code)]

/// The example file of spec section 2, exactly 233 bytes.
pub const MONEY_TEST: &str = "import { roundMoney } from \"./money\";\n\ndescribe(\"roundMoney\", () => {\n  it(\"rounds half up\", () => {\n    expect(roundMoney(2.005)).toBe(2.01);\n  });\n\n  it(\"keeps whole cents\", () => {\n    expect(roundMoney(4.2)).toBe(4.2);\n  });\n});\n";
/// The spec's other texts, built from MONEY_TEST by the edits the spec names.
pub const NEW_TEST: &str =
    "  it(\"rounds half down\", () => {\n    expect(roundMoney(2.004)).toBe(2.0);\n  });\n\n"; // 81 bytes, inserted at 150
pub const NEGATIVE_TEST: &str = "  it(\"rounds negative amounts\", () => {\n    expect(roundMoney(-2.005)).toBe(-2.01);\n  });\n\n"; // 91 bytes
