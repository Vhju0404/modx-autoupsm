package store

// MapPreset danh sách toàn bộ map train Sức Mạnh chuẩn 3 hành tinh NRO chính.
type MapPreset struct {
	ID     int    `json:"id"`
	Name   string `json:"name"`
	Planet string `json:"planet"`
}

func PresetSKHMaps() []MapPreset {
	return []MapPreset{
		{ID: -1, Name: "Tự động Leo Thang Map theo Sức Mạnh", Planet: "ALL"},
		{ID: 0, Name: "0 — Làng Aru (Mộc nhân · TĐ)", Planet: "TĐ"},
		{ID: 1, Name: "1 — Đồi hoa cúc (Khủng long · TĐ)", Planet: "TĐ"},
		{ID: 2, Name: "2 — Thung lũng tre (Lợn lòi · TĐ)", Planet: "TĐ"},
		{ID: 3, Name: "3 — Rừng nấm (Khủng long mẹ / Thằn lằn · TĐ)", Planet: "TĐ"},
		{ID: 4, Name: "4 — Rừng xương (Quái 12K HP · TĐ)", Planet: "TĐ"},
		{ID: 5, Name: "5 — Đảo Kamê (TĐ)", Planet: "TĐ"},
		{ID: 6, Name: "6 — Đông Karin (Quái 20K HP · TĐ)", Planet: "TĐ"},
		{ID: 27, Name: "27 — Rừng bamboo (Phi long · TĐ)", Planet: "TĐ"},
		{ID: 28, Name: "28 — Rừng dương xỉ (Phi long mẹ · TĐ)", Planet: "TĐ"},
		{ID: 29, Name: "29 — Nam Kamê (Quái 6K HP · TĐ)", Planet: "TĐ"},
		{ID: 30, Name: "30 — Đảo Bulông (Quái 24K HP · TĐ)", Planet: "TĐ"},
		{ID: 7, Name: "7 — Làng Mori (Mộc nhân · NM)", Planet: "NM"},
		{ID: 8, Name: "8 — Đồi nấm tím (Lợn lòi · NM)", Planet: "NM"},
		{ID: 9, Name: "9 — Thị trấn Moori (Lợn lòi mẹ · NM)", Planet: "NM"},
		{ID: 10, Name: "10 — Thung lũng Namếc (Quái 20K HP · NM)", Planet: "NM"},
		{ID: 11, Name: "11 — Thung lũng Maima (Thằn lằn · NM)", Planet: "NM"},
		{ID: 12, Name: "12 — Vực Maima (Quái 12K HP · NM)", Planet: "NM"},
		{ID: 13, Name: "13 — Đảo Guru (NM)", Planet: "NM"},
		{ID: 31, Name: "31 — Núi hoa vàng (Phi long · NM)", Planet: "NM"},
		{ID: 32, Name: "32 — Núi hoa tím (Phi long mẹ · NM)", Planet: "NM"},
		{ID: 33, Name: "33 — Nam Guru (Quái 6K HP · NM)", Planet: "NM"},
		{ID: 34, Name: "34 — Đông Nam Guru (Quái 24K HP · NM)", Planet: "NM"},
		{ID: 14, Name: "14 — Làng Kakarot (Mộc nhân · XD)", Planet: "XD"},
		{ID: 15, Name: "15 — Đồi hoang (Quỷ đất · XD)", Planet: "XD"},
		{ID: 16, Name: "16 — Làng Plant (Quỷ đất mẹ · XD)", Planet: "XD"},
		{ID: 17, Name: "17 — Rừng nguyên sinh (Thằn lằn · XD)", Planet: "XD"},
		{ID: 18, Name: "18 — Rừng thông Xayda (Quái 12K HP · XD)", Planet: "XD"},
		{ID: 20, Name: "20 — Vách núi Đen (Quái 20K HP · XD)", Planet: "XD"},
		{ID: 35, Name: "35 — Rừng cọ (Phi long · XD)", Planet: "XD"},
		{ID: 36, Name: "36 — Rừng đá (Phi long mẹ · XD)", Planet: "XD"},
		{ID: 37, Name: "37 — Thung lũng Đen (Quái 6K HP · XD)", Planet: "XD"},
		{ID: 38, Name: "38 — Bờ vực Đen (Quái 24K HP · XD)", Planet: "XD"},
		{ID: 68, Name: "68 — Thung lũng Nappa (Kuku · Nappa)", Planet: "ALL"},
		{ID: 69, Name: "69 — Vực Nappa (Mập Đầu Đinh · Nappa)", Planet: "ALL"},
		{ID: 70, Name: "70 — Núi Nappa (Rambo · Nappa)", Planet: "ALL"},
	}
}
