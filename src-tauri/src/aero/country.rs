// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Marc Hoffmann (b14ckyy)

// Position → ISO 3166 alpha-2 country codes for the per-country OpenAIP fetch. tzf-rs carries the
// un-merged timezone boundaries (one zone per country), so the zone name decides the country.

use crate::flightlog::timezone::finder;

/// Probe radius around the reference: countries within it are loaded as neighbours.
pub const NEIGHBOUR_RADIUS_KM: f64 = 50.0;
const PROBE_BEARINGS: usize = 16;

/// Zone → country, sorted by zone. From IANA tzdb `zone.tab` (public domain).
static ZONE_COUNTRY: &[(&str, &str)] = &[
    ("Africa/Abidjan", "CI"), ("Africa/Accra", "GH"), ("Africa/Addis_Ababa", "ET"), ("Africa/Algiers", "DZ"),
    ("Africa/Asmara", "ER"), ("Africa/Bamako", "ML"), ("Africa/Bangui", "CF"), ("Africa/Banjul", "GM"),
    ("Africa/Bissau", "GW"), ("Africa/Blantyre", "MW"), ("Africa/Brazzaville", "CG"),
    ("Africa/Bujumbura", "BI"), ("Africa/Cairo", "EG"), ("Africa/Casablanca", "MA"), ("Africa/Ceuta", "ES"),
    ("Africa/Conakry", "GN"), ("Africa/Dakar", "SN"), ("Africa/Dar_es_Salaam", "TZ"),
    ("Africa/Djibouti", "DJ"), ("Africa/Douala", "CM"), ("Africa/El_Aaiun", "EH"), ("Africa/Freetown", "SL"),
    ("Africa/Gaborone", "BW"), ("Africa/Harare", "ZW"), ("Africa/Johannesburg", "ZA"), ("Africa/Juba", "SS"),
    ("Africa/Kampala", "UG"), ("Africa/Khartoum", "SD"), ("Africa/Kigali", "RW"), ("Africa/Kinshasa", "CD"),
    ("Africa/Lagos", "NG"), ("Africa/Libreville", "GA"), ("Africa/Lome", "TG"), ("Africa/Luanda", "AO"),
    ("Africa/Lubumbashi", "CD"), ("Africa/Lusaka", "ZM"), ("Africa/Malabo", "GQ"), ("Africa/Maputo", "MZ"),
    ("Africa/Maseru", "LS"), ("Africa/Mbabane", "SZ"), ("Africa/Mogadishu", "SO"), ("Africa/Monrovia", "LR"),
    ("Africa/Nairobi", "KE"), ("Africa/Ndjamena", "TD"), ("Africa/Niamey", "NE"), ("Africa/Nouakchott", "MR"),
    ("Africa/Ouagadougou", "BF"), ("Africa/Porto-Novo", "BJ"), ("Africa/Sao_Tome", "ST"),
    ("Africa/Tripoli", "LY"), ("Africa/Tunis", "TN"), ("Africa/Windhoek", "NA"), ("America/Adak", "US"),
    ("America/Anchorage", "US"), ("America/Anguilla", "AI"), ("America/Antigua", "AG"),
    ("America/Araguaina", "BR"), ("America/Argentina/Buenos_Aires", "AR"),
    ("America/Argentina/Catamarca", "AR"), ("America/Argentina/Cordoba", "AR"),
    ("America/Argentina/Jujuy", "AR"), ("America/Argentina/La_Rioja", "AR"),
    ("America/Argentina/Mendoza", "AR"), ("America/Argentina/Rio_Gallegos", "AR"),
    ("America/Argentina/Salta", "AR"), ("America/Argentina/San_Juan", "AR"),
    ("America/Argentina/San_Luis", "AR"), ("America/Argentina/Tucuman", "AR"),
    ("America/Argentina/Ushuaia", "AR"), ("America/Aruba", "AW"), ("America/Asuncion", "PY"),
    ("America/Atikokan", "CA"), ("America/Bahia", "BR"), ("America/Bahia_Banderas", "MX"),
    ("America/Barbados", "BB"), ("America/Belem", "BR"), ("America/Belize", "BZ"),
    ("America/Blanc-Sablon", "CA"), ("America/Boa_Vista", "BR"), ("America/Bogota", "CO"),
    ("America/Boise", "US"), ("America/Cambridge_Bay", "CA"), ("America/Campo_Grande", "BR"),
    ("America/Cancun", "MX"), ("America/Caracas", "VE"), ("America/Cayenne", "GF"), ("America/Cayman", "KY"),
    ("America/Chicago", "US"), ("America/Chihuahua", "MX"), ("America/Ciudad_Juarez", "MX"),
    ("America/Costa_Rica", "CR"), ("America/Coyhaique", "CL"), ("America/Creston", "CA"),
    ("America/Cuiaba", "BR"), ("America/Curacao", "CW"), ("America/Danmarkshavn", "GL"),
    ("America/Dawson", "CA"), ("America/Dawson_Creek", "CA"), ("America/Denver", "US"),
    ("America/Detroit", "US"), ("America/Dominica", "DM"), ("America/Edmonton", "CA"),
    ("America/Eirunepe", "BR"), ("America/El_Salvador", "SV"), ("America/Fort_Nelson", "CA"),
    ("America/Fortaleza", "BR"), ("America/Glace_Bay", "CA"), ("America/Goose_Bay", "CA"),
    ("America/Grand_Turk", "TC"), ("America/Grenada", "GD"), ("America/Guadeloupe", "GP"),
    ("America/Guatemala", "GT"), ("America/Guayaquil", "EC"), ("America/Guyana", "GY"),
    ("America/Halifax", "CA"), ("America/Havana", "CU"), ("America/Hermosillo", "MX"),
    ("America/Indiana/Indianapolis", "US"), ("America/Indiana/Knox", "US"), ("America/Indiana/Marengo", "US"),
    ("America/Indiana/Petersburg", "US"), ("America/Indiana/Tell_City", "US"),
    ("America/Indiana/Vevay", "US"), ("America/Indiana/Vincennes", "US"), ("America/Indiana/Winamac", "US"),
    ("America/Inuvik", "CA"), ("America/Iqaluit", "CA"), ("America/Jamaica", "JM"), ("America/Juneau", "US"),
    ("America/Kentucky/Louisville", "US"), ("America/Kentucky/Monticello", "US"),
    ("America/Kralendijk", "BQ"), ("America/La_Paz", "BO"), ("America/Lima", "PE"),
    ("America/Los_Angeles", "US"), ("America/Lower_Princes", "SX"), ("America/Maceio", "BR"),
    ("America/Managua", "NI"), ("America/Manaus", "BR"), ("America/Marigot", "MF"),
    ("America/Martinique", "MQ"), ("America/Matamoros", "MX"), ("America/Mazatlan", "MX"),
    ("America/Menominee", "US"), ("America/Merida", "MX"), ("America/Metlakatla", "US"),
    ("America/Mexico_City", "MX"), ("America/Miquelon", "PM"), ("America/Moncton", "CA"),
    ("America/Monterrey", "MX"), ("America/Montevideo", "UY"), ("America/Montserrat", "MS"),
    ("America/Nassau", "BS"), ("America/New_York", "US"), ("America/Nome", "US"), ("America/Noronha", "BR"),
    ("America/North_Dakota/Beulah", "US"), ("America/North_Dakota/Center", "US"),
    ("America/North_Dakota/New_Salem", "US"), ("America/Nuuk", "GL"), ("America/Ojinaga", "MX"),
    ("America/Panama", "PA"), ("America/Paramaribo", "SR"), ("America/Phoenix", "US"),
    ("America/Port-au-Prince", "HT"), ("America/Port_of_Spain", "TT"), ("America/Porto_Velho", "BR"),
    ("America/Puerto_Rico", "PR"), ("America/Punta_Arenas", "CL"), ("America/Rankin_Inlet", "CA"),
    ("America/Recife", "BR"), ("America/Regina", "CA"), ("America/Resolute", "CA"),
    ("America/Rio_Branco", "BR"), ("America/Santarem", "BR"), ("America/Santiago", "CL"),
    ("America/Santo_Domingo", "DO"), ("America/Sao_Paulo", "BR"), ("America/Scoresbysund", "GL"),
    ("America/Sitka", "US"), ("America/St_Barthelemy", "BL"), ("America/St_Johns", "CA"),
    ("America/St_Kitts", "KN"), ("America/St_Lucia", "LC"), ("America/St_Thomas", "VI"),
    ("America/St_Vincent", "VC"), ("America/Swift_Current", "CA"), ("America/Tegucigalpa", "HN"),
    ("America/Thule", "GL"), ("America/Tijuana", "MX"), ("America/Toronto", "CA"), ("America/Tortola", "VG"),
    ("America/Vancouver", "CA"), ("America/Whitehorse", "CA"), ("America/Winnipeg", "CA"),
    ("America/Yakutat", "US"), ("Antarctica/Casey", "AQ"), ("Antarctica/Davis", "AQ"),
    ("Antarctica/DumontDUrville", "AQ"), ("Antarctica/Macquarie", "AU"), ("Antarctica/Mawson", "AQ"),
    ("Antarctica/McMurdo", "AQ"), ("Antarctica/Palmer", "AQ"), ("Antarctica/Rothera", "AQ"),
    ("Antarctica/Syowa", "AQ"), ("Antarctica/Troll", "AQ"), ("Antarctica/Vostok", "AQ"),
    ("Arctic/Longyearbyen", "SJ"), ("Asia/Aden", "YE"), ("Asia/Almaty", "KZ"), ("Asia/Amman", "JO"),
    ("Asia/Anadyr", "RU"), ("Asia/Aqtau", "KZ"), ("Asia/Aqtobe", "KZ"), ("Asia/Ashgabat", "TM"),
    ("Asia/Atyrau", "KZ"), ("Asia/Baghdad", "IQ"), ("Asia/Bahrain", "BH"), ("Asia/Baku", "AZ"),
    ("Asia/Bangkok", "TH"), ("Asia/Barnaul", "RU"), ("Asia/Beirut", "LB"), ("Asia/Bishkek", "KG"),
    ("Asia/Brunei", "BN"), ("Asia/Chita", "RU"), ("Asia/Colombo", "LK"), ("Asia/Damascus", "SY"),
    ("Asia/Dhaka", "BD"), ("Asia/Dili", "TL"), ("Asia/Dubai", "AE"), ("Asia/Dushanbe", "TJ"),
    ("Asia/Famagusta", "CY"), ("Asia/Gaza", "PS"), ("Asia/Hebron", "PS"), ("Asia/Ho_Chi_Minh", "VN"),
    ("Asia/Hong_Kong", "HK"), ("Asia/Hovd", "MN"), ("Asia/Irkutsk", "RU"), ("Asia/Jakarta", "ID"),
    ("Asia/Jayapura", "ID"), ("Asia/Jerusalem", "IL"), ("Asia/Kabul", "AF"), ("Asia/Kamchatka", "RU"),
    ("Asia/Karachi", "PK"), ("Asia/Kathmandu", "NP"), ("Asia/Khandyga", "RU"), ("Asia/Kolkata", "IN"),
    ("Asia/Krasnoyarsk", "RU"), ("Asia/Kuala_Lumpur", "MY"), ("Asia/Kuching", "MY"), ("Asia/Kuwait", "KW"),
    ("Asia/Macau", "MO"), ("Asia/Magadan", "RU"), ("Asia/Makassar", "ID"), ("Asia/Manila", "PH"),
    ("Asia/Muscat", "OM"), ("Asia/Nicosia", "CY"), ("Asia/Novokuznetsk", "RU"), ("Asia/Novosibirsk", "RU"),
    ("Asia/Omsk", "RU"), ("Asia/Oral", "KZ"), ("Asia/Phnom_Penh", "KH"), ("Asia/Pontianak", "ID"),
    ("Asia/Pyongyang", "KP"), ("Asia/Qatar", "QA"), ("Asia/Qostanay", "KZ"), ("Asia/Qyzylorda", "KZ"),
    ("Asia/Riyadh", "SA"), ("Asia/Sakhalin", "RU"), ("Asia/Samarkand", "UZ"), ("Asia/Seoul", "KR"),
    ("Asia/Shanghai", "CN"), ("Asia/Singapore", "SG"), ("Asia/Srednekolymsk", "RU"), ("Asia/Taipei", "TW"),
    ("Asia/Tashkent", "UZ"), ("Asia/Tbilisi", "GE"), ("Asia/Tehran", "IR"), ("Asia/Thimphu", "BT"),
    ("Asia/Tokyo", "JP"), ("Asia/Tomsk", "RU"), ("Asia/Ulaanbaatar", "MN"), ("Asia/Urumqi", "CN"),
    ("Asia/Ust-Nera", "RU"), ("Asia/Vientiane", "LA"), ("Asia/Vladivostok", "RU"), ("Asia/Yakutsk", "RU"),
    ("Asia/Yangon", "MM"), ("Asia/Yekaterinburg", "RU"), ("Asia/Yerevan", "AM"), ("Atlantic/Azores", "PT"),
    ("Atlantic/Bermuda", "BM"), ("Atlantic/Canary", "ES"), ("Atlantic/Cape_Verde", "CV"),
    ("Atlantic/Faroe", "FO"), ("Atlantic/Madeira", "PT"), ("Atlantic/Reykjavik", "IS"),
    ("Atlantic/South_Georgia", "GS"), ("Atlantic/St_Helena", "SH"), ("Atlantic/Stanley", "FK"),
    ("Australia/Adelaide", "AU"), ("Australia/Brisbane", "AU"), ("Australia/Broken_Hill", "AU"),
    ("Australia/Darwin", "AU"), ("Australia/Eucla", "AU"), ("Australia/Hobart", "AU"),
    ("Australia/Lindeman", "AU"), ("Australia/Lord_Howe", "AU"), ("Australia/Melbourne", "AU"),
    ("Australia/Perth", "AU"), ("Australia/Sydney", "AU"), ("Europe/Amsterdam", "NL"),
    ("Europe/Andorra", "AD"), ("Europe/Astrakhan", "RU"), ("Europe/Athens", "GR"), ("Europe/Belgrade", "RS"),
    ("Europe/Berlin", "DE"), ("Europe/Bratislava", "SK"), ("Europe/Brussels", "BE"),
    ("Europe/Bucharest", "RO"), ("Europe/Budapest", "HU"), ("Europe/Busingen", "DE"),
    ("Europe/Chisinau", "MD"), ("Europe/Copenhagen", "DK"), ("Europe/Dublin", "IE"),
    ("Europe/Gibraltar", "GI"), ("Europe/Guernsey", "GG"), ("Europe/Helsinki", "FI"),
    ("Europe/Isle_of_Man", "IM"), ("Europe/Istanbul", "TR"), ("Europe/Jersey", "JE"),
    ("Europe/Kaliningrad", "RU"), ("Europe/Kirov", "RU"), ("Europe/Kyiv", "UA"), ("Europe/Lisbon", "PT"),
    ("Europe/Ljubljana", "SI"), ("Europe/London", "GB"), ("Europe/Luxembourg", "LU"), ("Europe/Madrid", "ES"),
    ("Europe/Malta", "MT"), ("Europe/Mariehamn", "AX"), ("Europe/Minsk", "BY"), ("Europe/Monaco", "MC"),
    ("Europe/Moscow", "RU"), ("Europe/Oslo", "NO"), ("Europe/Paris", "FR"), ("Europe/Podgorica", "ME"),
    ("Europe/Prague", "CZ"), ("Europe/Riga", "LV"), ("Europe/Rome", "IT"), ("Europe/Samara", "RU"),
    ("Europe/San_Marino", "SM"), ("Europe/Sarajevo", "BA"), ("Europe/Saratov", "RU"),
    ("Europe/Simferopol", "UA"), ("Europe/Skopje", "MK"), ("Europe/Sofia", "BG"), ("Europe/Stockholm", "SE"),
    ("Europe/Tallinn", "EE"), ("Europe/Tirane", "AL"), ("Europe/Ulyanovsk", "RU"), ("Europe/Vaduz", "LI"),
    ("Europe/Vatican", "VA"), ("Europe/Vienna", "AT"), ("Europe/Vilnius", "LT"), ("Europe/Volgograd", "RU"),
    ("Europe/Warsaw", "PL"), ("Europe/Zagreb", "HR"), ("Europe/Zurich", "CH"), ("Indian/Antananarivo", "MG"),
    ("Indian/Chagos", "IO"), ("Indian/Christmas", "CX"), ("Indian/Cocos", "CC"), ("Indian/Comoro", "KM"),
    ("Indian/Kerguelen", "TF"), ("Indian/Mahe", "SC"), ("Indian/Maldives", "MV"), ("Indian/Mauritius", "MU"),
    ("Indian/Mayotte", "YT"), ("Indian/Reunion", "RE"), ("Pacific/Apia", "WS"), ("Pacific/Auckland", "NZ"),
    ("Pacific/Bougainville", "PG"), ("Pacific/Chatham", "NZ"), ("Pacific/Chuuk", "FM"),
    ("Pacific/Easter", "CL"), ("Pacific/Efate", "VU"), ("Pacific/Fakaofo", "TK"), ("Pacific/Fiji", "FJ"),
    ("Pacific/Funafuti", "TV"), ("Pacific/Galapagos", "EC"), ("Pacific/Gambier", "PF"),
    ("Pacific/Guadalcanal", "SB"), ("Pacific/Guam", "GU"), ("Pacific/Honolulu", "US"),
    ("Pacific/Kanton", "KI"), ("Pacific/Kiritimati", "KI"), ("Pacific/Kosrae", "FM"),
    ("Pacific/Kwajalein", "MH"), ("Pacific/Majuro", "MH"), ("Pacific/Marquesas", "PF"),
    ("Pacific/Midway", "UM"), ("Pacific/Nauru", "NR"), ("Pacific/Niue", "NU"), ("Pacific/Norfolk", "NF"),
    ("Pacific/Noumea", "NC"), ("Pacific/Pago_Pago", "AS"), ("Pacific/Palau", "PW"),
    ("Pacific/Pitcairn", "PN"), ("Pacific/Pohnpei", "FM"), ("Pacific/Port_Moresby", "PG"),
    ("Pacific/Rarotonga", "CK"), ("Pacific/Saipan", "MP"), ("Pacific/Tahiti", "PF"), ("Pacific/Tarawa", "KI"),
    ("Pacific/Tongatapu", "TO"), ("Pacific/Wake", "UM"), ("Pacific/Wallis", "WF"),
];

pub fn zone_country(zone: &str) -> Option<&'static str> {
    ZONE_COUNTRY.binary_search_by(|(z, _)| (*z).cmp(zone)).ok().map(|i| ZONE_COUNTRY[i].1)
}

fn push_countries_at(lat: f64, lon: f64, out: &mut Vec<String>) {
    // tzf-rs takes (longitude, latitude); open sea yields `Etc/*` or nothing, neither has a country.
    for zone in finder().get_tz_names(lon, lat) {
        if let Some(cc) = zone_country(zone) {
            if !out.iter().any(|c| c == cc) {
                out.push(cc.to_string());
            }
        }
    }
}

/// The country at the position first, then every other one hit by probe rings at `radius_km` and half of it.
pub fn countries_near(lat: f64, lon: f64, radius_km: f64) -> Vec<String> {
    let mut out = Vec::new();
    if !lat.is_finite() || !lon.is_finite() {
        return out;
    }
    push_countries_at(lat, lon, &mut out);
    for frac in [0.5, 1.0] {
        for i in 0..PROBE_BEARINGS {
            let bearing = i as f64 * 360.0 / PROBE_BEARINGS as f64;
            let (plat, plon) = destination(lat, lon, bearing, radius_km * frac);
            push_countries_at(plat, plon, &mut out);
        }
    }
    out
}

/// The union of `countries_near` over every centre, in centre order; the flag is set when a centre has no
/// country within the probe radius (off the coast).
pub fn countries_near_any(centres: &[(f64, f64)], radius_km: f64) -> (Vec<String>, bool) {
    let mut out: Vec<String> = Vec::new();
    let mut off_coast = false;
    for &(lat, lon) in centres {
        let near = countries_near(lat, lon, radius_km);
        off_coast |= near.is_empty();
        for c in near {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    (out, off_coast)
}

fn destination(lat: f64, lon: f64, bearing_deg: f64, dist_km: f64) -> (f64, f64) {
    let dr = dist_km / 6371.0;
    let (p1, l1, br) = (lat.to_radians(), lon.to_radians(), bearing_deg.to_radians());
    let p2 = (p1.sin() * dr.cos() + p1.cos() * dr.sin() * br.cos()).asin();
    let l2 = l1 + (br.sin() * dr.sin() * p1.cos()).atan2(dr.cos() - p1.sin() * p2.sin());
    let lon2 = (l2.to_degrees() + 540.0) % 360.0 - 180.0;
    (p2.to_degrees(), lon2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted_for_binary_search() {
        assert!(ZONE_COUNTRY.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn every_finder_zone_maps_to_a_country() {
        let missing: Vec<&str> = finder()
            .timezonenames()
            .into_iter()
            .filter(|z| !z.starts_with("Etc/") && zone_country(z).is_none())
            .collect();
        assert!(missing.is_empty(), "zones without a country: {missing:?}");
    }

    #[test]
    fn point_in_germany() {
        let c = countries_near(50.11, 8.68, NEIGHBOUR_RADIUS_KM); // Frankfurt
        assert_eq!(c, vec!["DE".to_string()]);
    }

    #[test]
    fn small_countries_are_their_own() {
        assert_eq!(countries_near(47.14, 9.52, 0.0), vec!["LI".to_string()]); // Vaduz
        assert_eq!(countries_near(49.61, 6.13, 0.0), vec!["LU".to_string()]); // Luxembourg
    }

    #[test]
    fn salzburg_sees_germany() {
        let c = countries_near(47.80, 13.04, NEIGHBOUR_RADIUS_KM);
        assert_eq!(c.first().map(String::as_str), Some("AT"));
        assert!(c.iter().any(|x| x == "DE"), "{c:?}");
    }

    #[test]
    fn basel_sees_germany_and_france() {
        let c = countries_near(47.56, 7.59, NEIGHBOUR_RADIUS_KM);
        assert_eq!(c.first().map(String::as_str), Some("CH"));
        assert!(c.iter().any(|x| x == "DE"), "{c:?}");
        assert!(c.iter().any(|x| x == "FR"), "{c:?}");
    }

    #[test]
    fn mid_atlantic_is_no_country() {
        assert!(countries_near(35.0, -40.0, NEIGHBOUR_RADIUS_KM).is_empty());
    }

    #[test]
    fn two_centres_union() {
        // Frankfurt + Basel: DE first, CH and FR added once each.
        let (c, off_coast) = countries_near_any(&[(50.11, 8.68), (47.56, 7.59)], NEIGHBOUR_RADIUS_KM);
        assert_eq!(c.first().map(String::as_str), Some("DE"));
        assert!(c.iter().any(|x| x == "CH") && c.iter().any(|x| x == "FR"), "{c:?}");
        assert_eq!(c.iter().filter(|x| *x == "DE").count(), 1, "{c:?}");
        assert!(!off_coast);
        // A centre at sea adds nothing but is reported.
        let (c, off_coast) = countries_near_any(&[(50.11, 8.68), (35.0, -40.0)], NEIGHBOUR_RADIUS_KM);
        assert_eq!(c, vec!["DE".to_string()]);
        assert!(off_coast);
    }

    #[test]
    fn destination_wraps_the_antimeridian() {
        let (_, lon) = destination(0.0, 179.9, 90.0, 50.0);
        assert!((-180.0..=180.0).contains(&lon) && lon < 0.0, "{lon}");
    }
}
