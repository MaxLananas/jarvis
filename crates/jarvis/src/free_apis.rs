//! Curated catalog of 60+ free NO-KEY APIs and free-tier AI providers for Jarvis (verified Dec 2026).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreeApiEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub requires_key: bool,
    pub base_url: &'static str,
    pub rate_limit: &'static str,
    pub description: &'static str,
}

pub fn catalog() -> Vec<FreeApiEntry> {
    vec![
        // --- Free NO-KEY AI Inference (Dec 2026 live-verified) ---
        FreeApiEntry { id: "kilo_ai_free", name: "Kilo AI Gateway (:free)", category: "ai", requires_key: false, base_url: "https://ai-gateway.kilo.ai/api/v1/chat/completions", rate_limit: "keyless anonymous", description: "14 free models + kilo-auto/free router, OpenAI-compatible" },
        FreeApiEntry { id: "pollinations_text", name: "Pollinations.ai Text", category: "ai", requires_key: false, base_url: "https://text.pollinations.ai/openai/chat/completions", rate_limit: "~1 req/45s, 100/day", description: "Anonymous OpenAI-compatible text endpoint (gpt-oss-20b / openai-fast)" },
        FreeApiEntry { id: "pollinations_image", name: "Pollinations.ai Image", category: "ai", requires_key: false, base_url: "https://image.pollinations.ai/prompt", rate_limit: "1 img/45s per IP", description: "Keyless image generation (sana model, up to 768x768)" },
        FreeApiEntry { id: "ovh_ai_free", name: "OVHcloud AI Endpoints", category: "ai", requires_key: false, base_url: "https://oai.endpoints.kepler.ai.cloud.ovh.net/v1/chat/completions", rate_limit: "strict anonymous limit", description: "Anonymous OpenAI-compatible endpoints (text / TTS)" },
        FreeApiEntry { id: "ollama_local", name: "Ollama Local", category: "ai", requires_key: false, base_url: "http://127.0.0.1:11434/v1", rate_limit: "unlimited (local)", description: "Offline local OpenAI-compatible inference" },
        // --- Free-tier AI Providers (free key, no card) ---
        FreeApiEntry { id: "openrouter_free", name: "OpenRouter (:free)", category: "ai", requires_key: true, base_url: "https://openrouter.ai/api/v1", rate_limit: "20 RPM / 50 RPD", description: "Router across :free LLM models (no card required)" },
        FreeApiEntry { id: "gemini_free", name: "Google Gemini AI Studio", category: "ai", requires_key: true, base_url: "https://generativelanguage.googleapis.com/v1beta", rate_limit: "Free tier", description: "Gemini Flash / Flash-Lite & Gemma models free tier" },
        FreeApiEntry { id: "groq_free", name: "Groq Free Tier", category: "ai", requires_key: true, base_url: "https://api.groq.com/openai/v1", rate_limit: "30 RPM / 1k-14.4k RPD", description: "Ultra-fast open-weight inference" },
        FreeApiEntry { id: "cohere_trial", name: "Cohere Trial API", category: "ai", requires_key: true, base_url: "https://api.cohere.com/v2", rate_limit: "20 RPM / 1,000/month", description: "Free trial key for Chat API" },
        // --- Weather ---
        FreeApiEntry { id: "open_meteo", name: "Open-Meteo", category: "weather", requires_key: false, base_url: "https://api.open-meteo.com/v1/forecast", rate_limit: "10,000/day", description: "Global 16-day forecasts, historical, air quality & marine" },
        FreeApiEntry { id: "wttr", name: "wttr.in", category: "weather", requires_key: false, base_url: "https://wttr.in", rate_limit: "fair use", description: "Simple JSON/text weather anywhere (?format=j1)" },
        FreeApiEntry { id: "seven_timer", name: "7Timer!", category: "weather", requires_key: false, base_url: "https://www.7timer.info/bin/api.pl", rate_limit: "fair use", description: "Global astro & civil weather forecasts" },
        FreeApiEntry { id: "nws_us", name: "National Weather Service", category: "weather", requires_key: false, base_url: "https://api.weather.gov", rate_limit: "User-Agent required", description: "Official US forecasts & severe weather alerts" },
        FreeApiEntry { id: "sunrise_sunset", name: "Sunrise-Sunset", category: "weather", requires_key: false, base_url: "https://api.sunrise-sunset.org/json", rate_limit: "unlimited", description: "Sunrise, sunset & twilight times by lat/lng" },
        // --- Geocoding & Geo ---
        FreeApiEntry { id: "nominatim", name: "Nominatim (OSM)", category: "geo", requires_key: false, base_url: "https://nominatim.openstreetmap.org", rate_limit: "1 req/s", description: "Global forward & reverse geocoding" },
        FreeApiEntry { id: "photon", name: "Photon (Komoot)", category: "geo", requires_key: false, base_url: "https://photon.komoot.io/api", rate_limit: "fair use", description: "Fast autocomplete geocoding" },
        FreeApiEntry { id: "adresse_fr", name: "API Adresse (data.gouv.fr)", category: "geo", requires_key: false, base_url: "https://api-adresse.data.gouv.fr/search", rate_limit: "generous", description: "Official French addresses forward & reverse" },
        FreeApiEntry { id: "zippopotam", name: "Zippopotam.us", category: "geo", requires_key: false, base_url: "https://api.zippopotam.us", rate_limit: "fair use", description: "Postal code lookup for ~60 countries" },
        FreeApiEntry { id: "postcodes_uk", name: "Postcodes.io", category: "geo", requires_key: false, base_url: "https://api.postcodes.io", rate_limit: "generous", description: "UK postcodes & admin geography" },
        FreeApiEntry { id: "ip_api", name: "ip-api.com", category: "geo", requires_key: false, base_url: "http://ip-api.com/json", rate_limit: "45 req/min", description: "IP geolocation (HTTP free tier)" },
        FreeApiEntry { id: "geojs", name: "GeoJS", category: "geo", requires_key: false, base_url: "https://get.geojs.io/v1/ip/geo.json", rate_limit: "generous", description: "HTTPS IP geolocation without key" },
        FreeApiEntry { id: "restcountries", name: "REST Countries", category: "geo", requires_key: false, base_url: "https://restcountries.com/v3.1", rate_limit: "unlimited", description: "Country metadata, currencies, languages & flags" },
        // --- Finance & Crypto ---
        FreeApiEntry { id: "frankfurter", name: "Frankfurter (ECB)", category: "finance", requires_key: false, base_url: "https://api.frankfurter.dev/v1/latest", rate_limit: "unlimited", description: "ECB currency exchange rates & history" },
        FreeApiEntry { id: "open_er_api", name: "ExchangeRate-API (Open)", category: "finance", requires_key: false, base_url: "https://open.er-api.com/v6/latest/USD", rate_limit: "daily updated", description: "160+ currency exchange rates (attribution req)" },
        FreeApiEntry { id: "alt_fng", name: "Alternative.me Fear & Greed", category: "finance", requires_key: false, base_url: "https://api.alternative.me/fng/", rate_limit: "generous", description: "Daily Crypto Fear & Greed index" },
        FreeApiEntry { id: "coingecko", name: "CoinGecko", category: "finance", requires_key: false, base_url: "https://api.coingecko.com/api/v3", rate_limit: "IP throttle", description: "Crypto prices, caps & market history (14,000+ coins)" },
        FreeApiEntry { id: "binance_pub", name: "Binance Public Market", category: "finance", requires_key: false, base_url: "https://data-api.binance.vision/api/v3", rate_limit: "high", description: "Spot tickers, orderbook & candles" },
        // --- Knowledge, Science & Space ---
        FreeApiEntry { id: "wikipedia", name: "Wikipedia REST API", category: "knowledge", requires_key: false, base_url: "https://fr.wikipedia.org/api/rest_v1", rate_limit: "fair use", description: "Article summaries, search & on-this-day" },
        FreeApiEntry { id: "openlibrary", name: "Open Library", category: "knowledge", requires_key: false, base_url: "https://openlibrary.org", rate_limit: "unlimited", description: "20M+ books, authors & ISBN metadata" },
        FreeApiEntry { id: "openalex", name: "OpenAlex", category: "science", requires_key: false, base_url: "https://api.openalex.org", rate_limit: "unlimited", description: "250M+ academic works, authors & citations" },
        FreeApiEntry { id: "arxiv", name: "arXiv API", category: "science", requires_key: false, base_url: "https://export.arxiv.org/api/query", rate_limit: "1 req/3s", description: "Scientific preprints & papers" },
        FreeApiEntry { id: "pubchem", name: "PubChem", category: "science", requires_key: false, base_url: "https://pubchem.ncbi.nlm.nih.gov/rest/pug", rate_limit: "fair use", description: "Chemical compounds & properties" },
        FreeApiEntry { id: "usgs_quake", name: "USGS Earthquakes", category: "science", requires_key: false, base_url: "https://earthquake.usgs.gov/fdsnws/event/1/query", rate_limit: "unlimited", description: "Real-time global earthquake feed" },
        FreeApiEntry { id: "nasa_apod", name: "NASA Open APIs", category: "science", requires_key: false, base_url: "https://api.nasa.gov/planetary/apod?api_key=DEMO_KEY", rate_limit: "30/hr DEMO_KEY", description: "Astronomy picture, asteroids & Mars photos" },
        FreeApiEntry { id: "spacex", name: "SpaceX API", category: "science", requires_key: false, base_url: "https://api.spacexdata.com/v5", rate_limit: "unlimited", description: "Launches, rockets, crew & missions" },
        FreeApiEntry { id: "open_notify", name: "Open Notify (ISS)", category: "science", requires_key: false, base_url: "http://api.open-notify.org/iss-now.json", rate_limit: "unlimited", description: "Real-time ISS position & astronauts in space" },
        FreeApiEntry { id: "disease_sh", name: "Open Disease Data", category: "science", requires_key: false, base_url: "https://disease.sh/v3", rate_limit: "fair use", description: "Global epidemiology statistics" },
        FreeApiEntry { id: "openfoodfacts", name: "Open Food Facts", category: "knowledge", requires_key: false, base_url: "https://world.openfoodfacts.org/api/v2", rate_limit: "User-Agent required", description: "Barcode nutrition & ingredients lookup" },
        // --- Language ---
        FreeApiEntry { id: "dictionary", name: "Free Dictionary API", category: "language", requires_key: false, base_url: "https://api.dictionaryapi.dev/api/v2/entries", rate_limit: "fair use", description: "Definitions, phonetics & synonyms" },
        FreeApiEntry { id: "mymemory", name: "MyMemory Translate", category: "language", requires_key: false, base_url: "https://api.mymemory.translated.net/get", rate_limit: "5,000 chars/day", description: "Quick text translation without API key" },
        // --- News & Dev ---
        FreeApiEntry { id: "hackernews", name: "Hacker News Firebase", category: "news", requires_key: false, base_url: "https://hacker-news.firebaseio.com/v0", rate_limit: "unlimited", description: "Top, new & best tech stories" },
        FreeApiEntry { id: "hn_algolia", name: "Hacker News Algolia Search", category: "news", requires_key: false, base_url: "https://hn.algolia.com/api/v1/search", rate_limit: "generous", description: "Full-text search across HN stories & comments" },
        FreeApiEntry { id: "dev_to", name: "DEV.to API", category: "news", requires_key: false, base_url: "https://dev.to/api/articles", rate_limit: "generous", description: "Developer articles & tutorials" },
        FreeApiEntry { id: "github_pub", name: "GitHub Public API", category: "dev", requires_key: false, base_url: "https://api.github.com", rate_limit: "60 req/hr unauth", description: "Repos, releases, issues & search" },
        FreeApiEntry { id: "crates_io", name: "crates.io API", category: "dev", requires_key: false, base_url: "https://crates.io/api/v1", rate_limit: "1 req/s + User-Agent", description: "Rust crate versions, downloads & docs" },
        FreeApiEntry { id: "npm_registry", name: "npm Registry API", category: "dev", requires_key: false, base_url: "https://registry.npmjs.org", rate_limit: "generous", description: "JS/TS package metadata" },
        FreeApiEntry { id: "public_apis_meta", name: "Public APIs Directory", category: "dev", requires_key: false, base_url: "https://api.publicapis.org/entries", rate_limit: "unlimited", description: "Meta-directory of public APIs" },
        // --- Utilities, Design & Fun ---
        FreeApiEntry { id: "nager_holidays", name: "Nager.Date Holidays", category: "utility", requires_key: false, base_url: "https://date.nager.at/api/v3", rate_limit: "unlimited", description: "Public holidays for 100+ countries" },
        FreeApiEntry { id: "qr_server", name: "QR Server", category: "utility", requires_key: false, base_url: "https://api.qrserver.com/v1/create-qr-code/", rate_limit: "fair use", description: "Generate QR code images via URL" },
        FreeApiEntry { id: "color_api", name: "The Color API", category: "utility", requires_key: false, base_url: "https://www.thecolorapi.com/id", rate_limit: "unlimited", description: "Color names, schemes & conversions" },
        FreeApiEntry { id: "agify", name: "Agify", category: "utility", requires_key: false, base_url: "https://api.agify.io", rate_limit: "100 req/day", description: "Predict age from first name" },
        FreeApiEntry { id: "jsonplaceholder", name: "JSONPlaceholder", category: "dev", requires_key: false, base_url: "https://jsonplaceholder.typicode.com", rate_limit: "unlimited", description: "Fake REST API for prototyping" },
        FreeApiEntry { id: "randomuser", name: "Random User", category: "dev", requires_key: false, base_url: "https://randomuser.me/api/", rate_limit: "fair use", description: "Random user profiles for mock data" },
        FreeApiEntry { id: "tvmaze", name: "TVMaze", category: "media", requires_key: false, base_url: "https://api.tvmaze.com", rate_limit: "20 req/10s", description: "TV shows, schedules & episodes" },
        FreeApiEntry { id: "pokeapi", name: "PokéAPI", category: "media", requires_key: false, base_url: "https://pokeapi.co/api/v2", rate_limit: "100/min", description: "Pokémon metadata (1,000+ species)" },
        FreeApiEntry { id: "zenquotes", name: "ZenQuotes", category: "media", requires_key: false, base_url: "https://zenquotes.io/api/random", rate_limit: "fair use", description: "Random inspirational quotes" },
        FreeApiEntry { id: "adviceslip", name: "Advice Slip", category: "media", requires_key: false, base_url: "https://api.adviceslip.com/advice", rate_limit: "1 req/2s", description: "Random life advice" },
        FreeApiEntry { id: "catfact", name: "Cat Facts", category: "media", requires_key: false, base_url: "https://catfact.ninja/fact", rate_limit: "fair use", description: "Random cat facts" },
        FreeApiEntry { id: "dog_ceo", name: "Dog CEO", category: "media", requires_key: false, base_url: "https://dog.ceo/api/breeds/image/random", rate_limit: "unlimited", description: "Random dog images by breed" },
        FreeApiEntry { id: "chucknorris", name: "Chuck Norris Jokes", category: "media", requires_key: false, base_url: "https://api.chucknorris.io/jokes/random", rate_limit: "unlimited", description: "Random Chuck Norris jokes" },
    ]
}

pub fn filter_catalog(category: Option<&str>, only_keyless: bool) -> Vec<FreeApiEntry> {
    catalog()
        .into_iter()
        .filter(|e| !only_keyless || !e.requires_key)
        .filter(|e| category.map(|c| e.category == c).unwrap_or(true))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_60_plus_and_filters_work() {
        let all = catalog();
        assert!(all.len() >= 60);
        let keyless_ai = filter_catalog(Some("ai"), true);
        assert!(keyless_ai.len() >= 4);
        assert!(keyless_ai.iter().all(|a| !a.requires_key && a.category == "ai"));
    }
}
