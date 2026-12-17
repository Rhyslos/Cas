---------------------------------------------------------------------------------------------
-- Letters: capitals and small letters for every letter (æ, ø, å, é, Greek, Cyrillic …), and
-- the order text is sorted and compared in: alphabetical, ignoring capitals, with æ, ø and å
-- after z, as in Norwegian.
--
-- The runs below say which letters change into which: { first, last, how far, step }. For
-- `LOWER_RUNS`, each letter from `first` to `last` (counting by `step`) becomes the letter `how
-- far` along from it in small letters; `UPPER_RUNS` the same for capitals. They're worked out
-- from Rust's own tables by the test `letters_change_case_as_rust_says`.

-- The runs begin.
local LOWER_RUNS = {
	{ 0x00C0, 0x00D6, 32, 1 },
	{ 0x00D8, 0x00DE, 32, 1 },
	{ 0x0100, 0x012E, 1, 2 },
	{ 0x0132, 0x0136, 1, 2 },
	{ 0x0139, 0x0147, 1, 2 },
	{ 0x014A, 0x0176, 1, 2 },
	{ 0x0178, 0x0178, -121, 1 },
	{ 0x0179, 0x017D, 1, 2 },
	{ 0x0181, 0x0181, 210, 1 },
	{ 0x0182, 0x0184, 1, 2 },
	{ 0x0186, 0x0186, 206, 1 },
	{ 0x0187, 0x0187, 1, 1 },
	{ 0x0189, 0x018A, 205, 1 },
	{ 0x018B, 0x018B, 1, 1 },
	{ 0x018E, 0x018E, 79, 1 },
	{ 0x018F, 0x018F, 202, 1 },
	{ 0x0190, 0x0190, 203, 1 },
	{ 0x0191, 0x0191, 1, 1 },
	{ 0x0193, 0x0193, 205, 1 },
	{ 0x0194, 0x0194, 207, 1 },
	{ 0x0196, 0x0196, 211, 1 },
	{ 0x0197, 0x0197, 209, 1 },
	{ 0x0198, 0x0198, 1, 1 },
	{ 0x019C, 0x019C, 211, 1 },
	{ 0x019D, 0x019D, 213, 1 },
	{ 0x019F, 0x019F, 214, 1 },
	{ 0x01A0, 0x01A4, 1, 2 },
	{ 0x01A6, 0x01A6, 218, 1 },
	{ 0x01A7, 0x01A7, 1, 1 },
	{ 0x01A9, 0x01A9, 218, 1 },
	{ 0x01AC, 0x01AC, 1, 1 },
	{ 0x01AE, 0x01AE, 218, 1 },
	{ 0x01AF, 0x01AF, 1, 1 },
	{ 0x01B1, 0x01B2, 217, 1 },
	{ 0x01B3, 0x01B5, 1, 2 },
	{ 0x01B7, 0x01B7, 219, 1 },
	{ 0x01B8, 0x01B8, 1, 1 },
	{ 0x01BC, 0x01BC, 1, 1 },
	{ 0x01C4, 0x01C4, 2, 1 },
	{ 0x01C5, 0x01C5, 1, 1 },
	{ 0x01C7, 0x01C7, 2, 1 },
	{ 0x01C8, 0x01C8, 1, 1 },
	{ 0x01CA, 0x01CA, 2, 1 },
	{ 0x01CB, 0x01DB, 1, 2 },
	{ 0x01DE, 0x01EE, 1, 2 },
	{ 0x01F1, 0x01F1, 2, 1 },
	{ 0x01F2, 0x01F4, 1, 2 },
	{ 0x01F6, 0x01F6, -97, 1 },
	{ 0x01F7, 0x01F7, -56, 1 },
	{ 0x01F8, 0x021E, 1, 2 },
	{ 0x0220, 0x0220, -130, 1 },
	{ 0x0222, 0x0232, 1, 2 },
	{ 0x023A, 0x023A, 10795, 1 },
	{ 0x023B, 0x023B, 1, 1 },
	{ 0x023D, 0x023D, -163, 1 },
	{ 0x023E, 0x023E, 10792, 1 },
	{ 0x0241, 0x0241, 1, 1 },
	{ 0x0243, 0x0243, -195, 1 },
	{ 0x0244, 0x0244, 69, 1 },
	{ 0x0245, 0x0245, 71, 1 },
	{ 0x0246, 0x024E, 1, 2 },
	{ 0x0370, 0x0372, 1, 2 },
	{ 0x0376, 0x0376, 1, 1 },
	{ 0x037F, 0x037F, 116, 1 },
	{ 0x0386, 0x0386, 38, 1 },
	{ 0x0388, 0x038A, 37, 1 },
	{ 0x038C, 0x038C, 64, 1 },
	{ 0x038E, 0x038F, 63, 1 },
	{ 0x0391, 0x03A1, 32, 1 },
	{ 0x03A3, 0x03AB, 32, 1 },
	{ 0x03CF, 0x03CF, 8, 1 },
	{ 0x03D8, 0x03EE, 1, 2 },
	{ 0x03F4, 0x03F4, -60, 1 },
	{ 0x03F7, 0x03F7, 1, 1 },
	{ 0x03F9, 0x03F9, -7, 1 },
	{ 0x03FA, 0x03FA, 1, 1 },
	{ 0x03FD, 0x03FF, -130, 1 },
	{ 0x0400, 0x040F, 80, 1 },
	{ 0x0410, 0x042F, 32, 1 },
	{ 0x0460, 0x0480, 1, 2 },
	{ 0x048A, 0x04BE, 1, 2 },
	{ 0x04C0, 0x04C0, 15, 1 },
	{ 0x04C1, 0x04CD, 1, 2 },
	{ 0x04D0, 0x052E, 1, 2 },
	{ 0x0531, 0x0556, 48, 1 },
	{ 0x10A0, 0x10C5, 7264, 1 },
	{ 0x10C7, 0x10C7, 7264, 1 },
	{ 0x10CD, 0x10CD, 7264, 1 },
	{ 0x13A0, 0x13EF, 38864, 1 },
	{ 0x13F0, 0x13F5, 8, 1 },
	{ 0x1C89, 0x1C89, 1, 1 },
	{ 0x1C90, 0x1CBA, -3008, 1 },
	{ 0x1CBD, 0x1CBF, -3008, 1 },
	{ 0x1E00, 0x1E94, 1, 2 },
	{ 0x1E9E, 0x1E9E, -7615, 1 },
	{ 0x1EA0, 0x1EFE, 1, 2 },
	{ 0x1F08, 0x1F0F, -8, 1 },
	{ 0x1F18, 0x1F1D, -8, 1 },
	{ 0x1F28, 0x1F2F, -8, 1 },
	{ 0x1F38, 0x1F3F, -8, 1 },
	{ 0x1F48, 0x1F4D, -8, 1 },
	{ 0x1F59, 0x1F5F, -8, 2 },
	{ 0x1F68, 0x1F6F, -8, 1 },
	{ 0x1F88, 0x1F8F, -8, 1 },
	{ 0x1F98, 0x1F9F, -8, 1 },
	{ 0x1FA8, 0x1FAF, -8, 1 },
	{ 0x1FB8, 0x1FB9, -8, 1 },
	{ 0x1FBA, 0x1FBB, -74, 1 },
	{ 0x1FBC, 0x1FBC, -9, 1 },
	{ 0x1FC8, 0x1FCB, -86, 1 },
	{ 0x1FCC, 0x1FCC, -9, 1 },
	{ 0x1FD8, 0x1FD9, -8, 1 },
	{ 0x1FDA, 0x1FDB, -100, 1 },
	{ 0x1FE8, 0x1FE9, -8, 1 },
	{ 0x1FEA, 0x1FEB, -112, 1 },
	{ 0x1FEC, 0x1FEC, -7, 1 },
	{ 0x1FF8, 0x1FF9, -128, 1 },
	{ 0x1FFA, 0x1FFB, -126, 1 },
	{ 0x1FFC, 0x1FFC, -9, 1 },
}
local UPPER_RUNS = {
	{ 0x00B5, 0x00B5, 743, 1 },
	{ 0x00E0, 0x00F6, -32, 1 },
	{ 0x00F8, 0x00FE, -32, 1 },
	{ 0x00FF, 0x00FF, 121, 1 },
	{ 0x0101, 0x012F, -1, 2 },
	{ 0x0131, 0x0131, -232, 1 },
	{ 0x0133, 0x0137, -1, 2 },
	{ 0x013A, 0x0148, -1, 2 },
	{ 0x014B, 0x0177, -1, 2 },
	{ 0x017A, 0x017E, -1, 2 },
	{ 0x017F, 0x017F, -300, 1 },
	{ 0x0180, 0x0180, 195, 1 },
	{ 0x0183, 0x0185, -1, 2 },
	{ 0x0188, 0x0188, -1, 1 },
	{ 0x018C, 0x018C, -1, 1 },
	{ 0x0192, 0x0192, -1, 1 },
	{ 0x0195, 0x0195, 97, 1 },
	{ 0x0199, 0x0199, -1, 1 },
	{ 0x019A, 0x019A, 163, 1 },
	{ 0x019B, 0x019B, 42561, 1 },
	{ 0x019E, 0x019E, 130, 1 },
	{ 0x01A1, 0x01A5, -1, 2 },
	{ 0x01A8, 0x01A8, -1, 1 },
	{ 0x01AD, 0x01AD, -1, 1 },
	{ 0x01B0, 0x01B0, -1, 1 },
	{ 0x01B4, 0x01B6, -1, 2 },
	{ 0x01B9, 0x01B9, -1, 1 },
	{ 0x01BD, 0x01BD, -1, 1 },
	{ 0x01BF, 0x01BF, 56, 1 },
	{ 0x01C5, 0x01C5, -1, 1 },
	{ 0x01C6, 0x01C6, -2, 1 },
	{ 0x01C8, 0x01C8, -1, 1 },
	{ 0x01C9, 0x01C9, -2, 1 },
	{ 0x01CB, 0x01CB, -1, 1 },
	{ 0x01CC, 0x01CC, -2, 1 },
	{ 0x01CE, 0x01DC, -1, 2 },
	{ 0x01DD, 0x01DD, -79, 1 },
	{ 0x01DF, 0x01EF, -1, 2 },
	{ 0x01F2, 0x01F2, -1, 1 },
	{ 0x01F3, 0x01F3, -2, 1 },
	{ 0x01F5, 0x01F5, -1, 1 },
	{ 0x01F9, 0x021F, -1, 2 },
	{ 0x0223, 0x0233, -1, 2 },
	{ 0x023C, 0x023C, -1, 1 },
	{ 0x023F, 0x0240, 10815, 1 },
	{ 0x0242, 0x0242, -1, 1 },
	{ 0x0247, 0x024F, -1, 2 },
	{ 0x0250, 0x0250, 10783, 1 },
	{ 0x0251, 0x0251, 10780, 1 },
	{ 0x0252, 0x0252, 10782, 1 },
	{ 0x0253, 0x0253, -210, 1 },
	{ 0x0254, 0x0254, -206, 1 },
	{ 0x0256, 0x0257, -205, 1 },
	{ 0x0259, 0x0259, -202, 1 },
	{ 0x025B, 0x025B, -203, 1 },
	{ 0x025C, 0x025C, 42319, 1 },
	{ 0x0260, 0x0260, -205, 1 },
	{ 0x0261, 0x0261, 42315, 1 },
	{ 0x0263, 0x0263, -207, 1 },
	{ 0x0264, 0x0264, 42343, 1 },
	{ 0x0265, 0x0265, 42280, 1 },
	{ 0x0266, 0x0266, 42308, 1 },
	{ 0x0268, 0x0268, -209, 1 },
	{ 0x0269, 0x0269, -211, 1 },
	{ 0x026A, 0x026A, 42308, 1 },
	{ 0x026B, 0x026B, 10743, 1 },
	{ 0x026C, 0x026C, 42305, 1 },
	{ 0x026F, 0x026F, -211, 1 },
	{ 0x0271, 0x0271, 10749, 1 },
	{ 0x0272, 0x0272, -213, 1 },
	{ 0x0275, 0x0275, -214, 1 },
	{ 0x027D, 0x027D, 10727, 1 },
	{ 0x0280, 0x0280, -218, 1 },
	{ 0x0282, 0x0282, 42307, 1 },
	{ 0x0283, 0x0283, -218, 1 },
	{ 0x0287, 0x0287, 42282, 1 },
	{ 0x0288, 0x0288, -218, 1 },
	{ 0x0289, 0x0289, -69, 1 },
	{ 0x028A, 0x028B, -217, 1 },
	{ 0x028C, 0x028C, -71, 1 },
	{ 0x0292, 0x0292, -219, 1 },
	{ 0x029D, 0x029D, 42261, 1 },
	{ 0x029E, 0x029E, 42258, 1 },
	{ 0x0345, 0x0345, 84, 1 },
	{ 0x0371, 0x0373, -1, 2 },
	{ 0x0377, 0x0377, -1, 1 },
	{ 0x037B, 0x037D, 130, 1 },
	{ 0x03AC, 0x03AC, -38, 1 },
	{ 0x03AD, 0x03AF, -37, 1 },
	{ 0x03B1, 0x03C1, -32, 1 },
	{ 0x03C2, 0x03C2, -31, 1 },
	{ 0x03C3, 0x03CB, -32, 1 },
	{ 0x03CC, 0x03CC, -64, 1 },
	{ 0x03CD, 0x03CE, -63, 1 },
	{ 0x03D0, 0x03D0, -62, 1 },
	{ 0x03D1, 0x03D1, -57, 1 },
	{ 0x03D5, 0x03D5, -47, 1 },
	{ 0x03D6, 0x03D6, -54, 1 },
	{ 0x03D7, 0x03D7, -8, 1 },
	{ 0x03D9, 0x03EF, -1, 2 },
	{ 0x03F0, 0x03F0, -86, 1 },
	{ 0x03F1, 0x03F1, -80, 1 },
	{ 0x03F2, 0x03F2, 7, 1 },
	{ 0x03F3, 0x03F3, -116, 1 },
	{ 0x03F5, 0x03F5, -96, 1 },
	{ 0x03F8, 0x03F8, -1, 1 },
	{ 0x03FB, 0x03FB, -1, 1 },
	{ 0x0430, 0x044F, -32, 1 },
	{ 0x0450, 0x045F, -80, 1 },
	{ 0x0461, 0x0481, -1, 2 },
	{ 0x048B, 0x04BF, -1, 2 },
	{ 0x04C2, 0x04CE, -1, 2 },
	{ 0x04CF, 0x04CF, -15, 1 },
	{ 0x04D1, 0x052F, -1, 2 },
	{ 0x0561, 0x0586, -48, 1 },
	{ 0x10D0, 0x10FA, 3008, 1 },
	{ 0x10FD, 0x10FF, 3008, 1 },
	{ 0x13F8, 0x13FD, -8, 1 },
	{ 0x1C80, 0x1C80, -6254, 1 },
	{ 0x1C81, 0x1C81, -6253, 1 },
	{ 0x1C82, 0x1C82, -6244, 1 },
	{ 0x1C83, 0x1C84, -6242, 1 },
	{ 0x1C85, 0x1C85, -6243, 1 },
	{ 0x1C86, 0x1C86, -6236, 1 },
	{ 0x1C87, 0x1C87, -6181, 1 },
	{ 0x1C88, 0x1C88, 35266, 1 },
	{ 0x1C8A, 0x1C8A, -1, 1 },
	{ 0x1D79, 0x1D79, 35332, 1 },
	{ 0x1D7D, 0x1D7D, 3814, 1 },
	{ 0x1D8E, 0x1D8E, 35384, 1 },
	{ 0x1E01, 0x1E95, -1, 2 },
	{ 0x1E9B, 0x1E9B, -59, 1 },
	{ 0x1EA1, 0x1EFF, -1, 2 },
	{ 0x1F00, 0x1F07, 8, 1 },
	{ 0x1F10, 0x1F15, 8, 1 },
	{ 0x1F20, 0x1F27, 8, 1 },
	{ 0x1F30, 0x1F37, 8, 1 },
	{ 0x1F40, 0x1F45, 8, 1 },
	{ 0x1F51, 0x1F57, 8, 2 },
	{ 0x1F60, 0x1F67, 8, 1 },
	{ 0x1F70, 0x1F71, 74, 1 },
	{ 0x1F72, 0x1F75, 86, 1 },
	{ 0x1F76, 0x1F77, 100, 1 },
	{ 0x1F78, 0x1F79, 128, 1 },
	{ 0x1F7A, 0x1F7B, 112, 1 },
	{ 0x1F7C, 0x1F7D, 126, 1 },
	{ 0x1FB0, 0x1FB1, 8, 1 },
	{ 0x1FBE, 0x1FBE, -7205, 1 },
	{ 0x1FD0, 0x1FD1, 8, 1 },
	{ 0x1FE0, 0x1FE1, 8, 1 },
	{ 0x1FE5, 0x1FE5, 7, 1 },
}
-- The runs end.

do
	local LOWER, UPPER = {}, {}
	for _, r in LOWER_RUNS do
		for c = r[1], r[2], r[4] do
			LOWER[c] = c + r[3]
		end
	end
	for _, r in UPPER_RUNS do
		for c = r[1], r[2], r[4] do
			UPPER[c] = c + r[3]
		end
	end

	local function change(s: string, ascii, map): string
		if not string.find(s, "[\128-\255]") then
			return ascii(s)
		end
		local out = {}
		for _, c in utf8.codes(s) do
			if c < 128 then
				table.insert(out, ascii(string.char(c)))
			else
				table.insert(out, utf8.char(map[c] or c))
			end
		end
		return table.concat(out)
	end

	-- `name.upper()` and `name.lower()`.
	function V.upper(s: string): string
		return change(s, string.upper, UPPER)
	end
	function V.lower(s: string): string
		return change(s, string.lower, LOWER)
	end

	-- Where each letter sorts. Signs and spaces come first, then digits, then a to z, then
	-- æ, ø and å, then every other letter by its code. A letter with a mark on it sorts with
	-- the letter under it (é with e); ä sorts with æ and ö with ø, as in Norwegian, and ü
	-- with y.
	local A = 3000
	local WEIGHT = {}
	for i = 0, 25 do
		WEIGHT[97 + i] = { A + i }
	end
	WEIGHT[utf8.codepoint("æ")] = { A + 26 }
	WEIGHT[utf8.codepoint("ø")] = { A + 27 }
	WEIGHT[utf8.codepoint("å")] = { A + 28 }
	local SAME = "àa áa âa ãa äæ çc èe ée êe ëe ìi íi îi ïi ðd ñn òo óo ôo õo öø ùu úu ûu üy ýy ÿy "
		.. "āa ăa ąa ćc ĉc ċc čc ďd đd ēe ĕe ėe ęe ěe ĝg ğg ġg ģg ĥh ħh ĩi īi ĭi įi ıi ĵj ķk ĺl ļl "
		.. "ľl ŀl łl ńn ņn ňn ōo ŏo őø ŕr ŗr řr śs ŝs şs šs ţt ťt ŧt ũu ūu ŭu ůu űy ųu ŵw ŷy źz żz žz"
	for pair in string.gmatch(SAME, "%S+") do
		local codes = {}
		for _, c in utf8.codes(pair) do
			table.insert(codes, c)
		end
		WEIGHT[codes[1]] = WEIGHT[codes[2]]
	end
	WEIGHT[utf8.codepoint("ß")] = { A + 18, A + 18 } -- ss
	WEIGHT[utf8.codepoint("þ")] = { A + 19, A + 7 } -- th
	WEIGHT[utf8.codepoint("œ")] = { A + 27 } -- with ø

	-- The weights text sorts by, one or more for each letter.
	local function key(s: string): { number }
		local out = {}
		for _, c in utf8.codes(s) do
			local small = if c < 128 then (if c >= 65 and c <= 90 then c + 32 else c) else (LOWER[c] or c)
			local w = WEIGHT[small]
			if w then
				for _, x in w do
					table.insert(out, x)
				end
			elseif small >= 48 and small <= 57 then
				table.insert(out, 2000 + small)
			elseif small < 128 then
				table.insert(out, 1000 + small)
			else
				table.insert(out, 10000 + small)
			end
		end
		return out
	end
	V.text_key = key

	-- Compares two keys: below 0 when `a` comes first, 0 when they're the same.
	local function compare_keys(a, b): number
		for i = 1, math.min(#a, #b) do
			if a[i] ~= b[i] then
				return a[i] - b[i]
			end
		end
		return #a - #b
	end

	-- Compares two pieces of text alphabetically: below 0 when `a` comes first, above 0 when
	-- `b` does, and 0 only when they're the very same text. Text that's alike but for capitals
	-- or marks (`"Ada"`, `"ada"`) comes in the order of its letters' codes, so the order is
	-- always the same.
	local function compare_whole(a: string, b: string): number
		local c = compare_keys(key(a), key(b))
		if c ~= 0 then
			return c
		end
		return if a < b then -1 else 1
	end

	-- Where a letter from a to z, A to Z, 0 to 9, or a sign or space sorts (a byte below 128):
	-- one weight each, as `key` gives.
	local ASCII = {}
	for c = 0, 127 do
		local small = if c >= 65 and c <= 90 then c + 32 else c
		local w = WEIGHT[small]
		ASCII[c] = if w then w[1] elseif small >= 48 and small <= 57 then 2000 + small else 1000 + small
	end

	-- Compares letter by letter until the two differ (0.32), rather than working out both keys
	-- first, giving the very same answer. Letters from a to z, digits, signs and spaces are
	-- compared straight away; at the first letter beyond those (é, ø, ß …) in either, the
	-- two are compared the whole way, as before.
	@native function V.text_compare(a: string, b: string): number
		if a == b then
			return 0
		end
		local na, nb = #a, #b
		local n = if na < nb then na else nb
		for i = 1, n do
			local x, y = string.byte(a, i), string.byte(b, i)
			if x >= 128 or y >= 128 then
				return compare_whole(a, b)
			end
			if x ~= y then
				local wx, wy = ASCII[x], ASCII[y]
				if wx ~= wy then
					return wx - wy
				end
			end
		end
		-- One is the start of the other, letter for letter (but for capitals): the shorter comes
		-- first, unless the rest of the longer has letters beyond a to z, which may weigh more.
		local rest = if na > nb then a else b
		for i = n + 1, #rest do
			if string.byte(rest, i) >= 128 then
				return compare_whole(a, b)
			end
		end
		if na ~= nb then
			return na - nb
		end
		return if a < b then -1 else 1
	end

	table.insert(OLD_WAYS, function()
		V.text_compare = function(a: string, b: string): number
			if a == b then
				return 0
			end
			return compare_whole(a, b)
		end
	end)

	-- Sorts a list of text alphabetically, working out each one's key only once.
	function V.text_sort(list: { string }, merge_sort)
		local keys = {}
		for _, s in list do
			if keys[s] == nil then
				keys[s] = key(s)
			end
		end
		return merge_sort(list, function(a, b)
			if a == b then
				return false
			end
			local c = compare_keys(keys[a], keys[b])
			if c ~= 0 then
				return c < 0
			end
			return a < b
		end)
	end
end

---------------------------------------------------------------------------------------------
-- More text tools (0.38). Positions and counts are in letters, as `count()` counts them, not in
-- the bytes text is kept in underneath: "blåbær".slice(2, 3) is "åb". Text is matched as it's
-- written, never as a pattern.

-- `text.replace("a", "b")`: the first "a" replaced with "b". Empty text to look for is found
-- nowhere, and the text stays as it is.
function V.replace(s: string, from: string, to: string): string
	if from == "" then
		return s
	end
	local i, j = string.find(s, from, 1, true)
	if i == nil then
		return s
	end
	return string.sub(s, 1, i - 1) .. to .. string.sub(s, j + 1)
end

-- `text.replaceAll("a", "b")`: every "a" replaced with "b", from the start, none overlapping.
function V.replace_all(s: string, from: string, to: string): string
	if from == "" then
		return s
	end
	local i, j = string.find(s, from, 1, true)
	if i == nil then
		return s
	end
	local parts = {}
	local start = 1
	while i ~= nil do
		parts[#parts + 1] = string.sub(s, start, i - 1)
		start = j + 1
		i, j = string.find(s, from, start, true)
	end
	parts[#parts + 1] = string.sub(s, start)
	return table.concat(parts, to)
end

function V.starts_with(s: string, start: string): boolean
	return string.sub(s, 1, #start) == start
end

function V.ends_with(s: string, ending: string): boolean
	return ending == "" or string.sub(s, -#ending) == ending
end

-- `text.indexOf("x")`: how many letters come before the first "x", or nothing when there's
-- none. Empty text is found at 0.
function V.index_of(s: string, part: string): number?
	local i = string.find(s, part, 1, true)
	if i == nil then
		return nil
	end
	return utf8.len(s, 1, i - 1) or (i - 1)
end

-- `text.slice(start, last)`: the letters from letter `start` to letter `last`, both included
-- (counted from 0); up to the end when `last` runs past it, and "" when `last` comes before
-- `start`.
function V.text_slice(s: string, start: number, last: number, name: string): string
	if start < 0 or last < 0 then
		local which = if start < 0 then "start" else "stop"
		local n = if start < 0 then start else last
		stop(
			name
				.. ".slice("
				.. V.int_text(start)
				.. ", "
				.. V.int_text(last)
				.. ") has a "
				.. which
				.. " below 0 ("
				.. V.int_text(n)
				.. "). Letters are counted from 0, and the stop is included: `"
				.. name
				.. ".slice(0, 2)` is the first three letters."
		)
	end
	if last < start then
		return ""
	end
	local from = utf8.offset(s, start + 1)
	if from == nil or from > #s then
		return ""
	end
	local to = utf8.offset(s, last - start + 2, from)
	if to == nil then
		return string.sub(s, from)
	end
	return string.sub(s, from, to - 1)
end

-- The longest text `repeat` makes: 100 million bytes.
local MOST_REPEATED = 100000000

function V.repeat_text(s: string, times: number, name: string): string
	if times < 0 then
		stop(
			name
				.. ".repeat("
				.. V.int_text(times)
				.. ") can't repeat text fewer than 0 times. Give it 0 or more: `"
				.. name
				.. ".repeat(3)`."
		)
	end
	if #s * times > MOST_REPEATED then
		stop(
			name
				.. ".repeat("
				.. V.int_text(times)
				.. ") would make text "
				.. V.int_text(#s * times)
				.. " bytes long, more than the most text can hold (100,000,000). Repeat it fewer times."
		)
	end
	return string.rep(s, times)
end
