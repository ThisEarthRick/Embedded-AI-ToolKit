// Embedded AI Toolkit ESP32 example (ESP-IDF 5.x, C++).
//
// Mirrors the MQTT contract in docs/MQTT_PROTOCOL.md and the Z-score detector
// in docs/ARCHITECTURE.md section 4.2:
//   - connects to Wi-Fi and synchronizes time with SNTP;
//   - connects to MQTT with client ID = username = device ID, token as password,
//     and a retained offline Last Will on the status topic;
//   - publishes retained online status and periodic temperature/humidity telemetry;
//   - runs edge Z-score inference and publishes results to the inference topic;
//   - receives commands (set_interval, set_edge_inference) on the commands topic.

#include <sys/time.h>

#include <cmath>
#include <cstdio>
#include <cstring>
#include <ctime>
#include <deque>
#include <string>
#include <utility>

#include "cJSON.h"
#include "esp_event.h"
#include "esp_log.h"
#include "esp_mqtt_client.h"
#include "esp_netif.h"
#include "esp_sntp.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "esp_wifi.h"
#include "freertos/FreeRTOS.h"
#include "freertos/event_groups.h"
#include "freertos/task.h"
#include "nvs_flash.h"

namespace {

constexpr const char *TAG = "eai-example";
constexpr EventBits_t WIFI_CONNECTED_BIT = BIT0;
constexpr double ANOMALY_THRESHOLD = 3.0;
constexpr size_t ANOMALY_WARMUP = 20;
constexpr size_t ANOMALY_WINDOW = 100;

EventGroupHandle_t g_wifi_events = nullptr;
esp_mqtt_client_handle_t g_mqtt_client = nullptr;
volatile bool g_mqtt_connected = false;
volatile bool g_edge_inference_enabled = true;
volatile int g_interval_ms = CONFIG_EAI_TELEMETRY_INTERVAL_MS;

std::string g_status_topic;
std::string g_telemetry_topic;
std::string g_inference_topic;
std::string g_commands_topic;
char g_last_will_payload[192];

// Same algorithm as backend/src/inference/zscore.rs and the Python SDK.
class ZScoreDetector {
public:
    ZScoreDetector(double threshold, size_t warmup_samples, size_t window_size)
        : threshold_(threshold), warmup_(warmup_samples), window_(window_size) {}

    std::pair<double, bool> update(double value) {
        double score = 0.0;
        bool is_anomaly = false;
        if (window_.size() >= warmup_) {
            const double n = static_cast<double>(window_.size());
            double sum = 0.0;
            for (double sample : window_) sum += sample;
            const double mean = sum / n;
            double sq_sum = 0.0;
            for (double sample : window_) {
                const double diff = sample - mean;
                sq_sum += diff * diff;
            }
            const double std_dev = std::sqrt(sq_sum / n);
            if (std::isfinite(std_dev) && std_dev > 1e-12) {
                score = (value - mean) / std_dev;
                if (std::isfinite(score)) {
                    is_anomaly = std::fabs(score) > threshold_;
                } else {
                    score = 0.0;
                }
            }
        }
        window_.push_back(value);
        while (window_.size() > window_) window_.pop_front();
        return {score, is_anomaly};
    }

private:
    double threshold_;
    size_t warmup_;
    size_t window_;
    std::deque<double> window_;
};

std::string iso8601_now() {
    struct timeval tv {};
    gettimeofday(&tv, nullptr);
    struct tm tm_utc {};
    gmtime_r(&tv.tv_sec, &tm_utc);
    char base[32];
    strftime(base, sizeof(base), "%Y-%m-%dT%H:%M:%S", &tm_utc);
    char out[48];
    snprintf(out, sizeof(out), "%s.%03ldZ", base, static_cast<long>(tv.tv_usec / 1000));
    return std::string(out);
}

void wifi_event_handler(void *arg, esp_event_base_t event_base, int32_t event_id,
                        void *event_data) {
    (void)arg;
    (void)event_data;
    if (event_base == WIFI_EVENT && event_id == WIFI_EVENT_STA_START) {
        esp_wifi_connect();
    } else if (event_base == WIFI_EVENT && event_id == WIFI_EVENT_STA_DISCONNECTED) {
        ESP_LOGW(TAG, "Wi-Fi disconnected, retrying");
        xEventGroupClearBits(g_wifi_events, WIFI_CONNECTED_BIT);
        esp_wifi_connect();
    } else if (event_base == IP_EVENT && event_id == IP_EVENT_STA_GOT_IP) {
        xEventGroupSetBits(g_wifi_events, WIFI_CONNECTED_BIT);
    }
}

void connect_wifi() {
    g_wifi_events = xEventGroupCreate();
    ESP_ERROR_CHECK(esp_netif_init());
    ESP_ERROR_CHECK(esp_event_loop_create_default());
    esp_netif_create_default_wifi_sta();

    wifi_init_config_t init_cfg = WIFI_INIT_CONFIG_DEFAULT();
    ESP_ERROR_CHECK(esp_wifi_init(&init_cfg));
    ESP_ERROR_CHECK(esp_event_handler_register(WIFI_EVENT, ESP_EVENT_ANY_ID,
                                               &wifi_event_handler, nullptr));
    ESP_ERROR_CHECK(esp_event_handler_register(IP_EVENT, IP_EVENT_STA_GOT_IP,
                                               &wifi_event_handler, nullptr));

    wifi_config_t wifi_cfg = {};
    strlcpy(reinterpret_cast<char *>(wifi_cfg.sta.ssid), CONFIG_EAI_WIFI_SSID,
            sizeof(wifi_cfg.sta.ssid));
    strlcpy(reinterpret_cast<char *>(wifi_cfg.sta.password), CONFIG_EAI_WIFI_PASSWORD,
            sizeof(wifi_cfg.sta.password));
    wifi_cfg.sta.threshold.authmode =
        strlen(CONFIG_EAI_WIFI_PASSWORD) == 0 ? WIFI_AUTH_OPEN : WIFI_AUTH_WPA2_PSK;

    ESP_ERROR_CHECK(esp_wifi_set_mode(WIFI_MODE_STA));
    ESP_ERROR_CHECK(esp_wifi_set_config(WIFI_IF_STA, &wifi_cfg));
    ESP_ERROR_CHECK(esp_wifi_start());

    ESP_LOGI(TAG, "Connecting to Wi-Fi '%s'", CONFIG_EAI_WIFI_SSID);
    xEventGroupWaitBits(g_wifi_events, WIFI_CONNECTED_BIT, pdFALSE, pdTRUE, portMAX_DELAY);
    ESP_LOGI(TAG, "Wi-Fi connected");
}

void sync_time() {
    esp_sntp_setoperatingmode(SNTP_OPMODE_POLL);
    esp_sntp_setservername(0, "pool.ntp.org");
    esp_sntp_init();
    for (int attempt = 0; attempt < 100; ++attempt) {
        const time_t now = time(nullptr);
        if (now > 1700000000) {
            ESP_LOGI(TAG, "SNTP time synchronized");
            return;
        }
        vTaskDelay(pdMS_TO_TICKS(200));
    }
    ESP_LOGW(TAG, "SNTP sync timed out; telemetry timestamps may be rejected");
}

void publish_json(const std::string &topic, cJSON *root) {
    char *text = cJSON_PrintUnformatted(root);
    if (text == nullptr) {
        return;
    }
    if (g_mqtt_connected) {
        esp_mqtt_client_publish(g_mqtt_client, topic.c_str(), text, 0, 1, 0);
    }
    cJSON_free(text);
}

void publish_status(const char *status) {
    cJSON *root = cJSON_CreateObject();
    cJSON_AddStringToObject(root, "device_id", CONFIG_EAI_DEVICE_ID);
    cJSON_AddStringToObject(root, "status", status);
    cJSON_AddStringToObject(root, "timestamp", iso8601_now().c_str());
    cJSON_AddStringToObject(root, "firmware_version", CONFIG_EAI_FIRMWARE_VERSION);
    char *text = cJSON_PrintUnformatted(root);
    if (text != nullptr && g_mqtt_connected) {
        esp_mqtt_client_publish(g_mqtt_client, g_status_topic.c_str(), text, 0, 1, 1);
    }
    if (text != nullptr) {
        cJSON_free(text);
    }
    cJSON_Delete(root);
}

void publish_telemetry(double temperature, double humidity, const std::string &timestamp) {
    cJSON *root = cJSON_CreateObject();
    cJSON_AddStringToObject(root, "device_id", CONFIG_EAI_DEVICE_ID);
    cJSON_AddStringToObject(root, "timestamp", timestamp.c_str());
    cJSON *measurements = cJSON_CreateObject();
    cJSON_AddNumberToObject(measurements, "temperature", temperature);
    cJSON_AddNumberToObject(measurements, "humidity", humidity);
    cJSON_AddItemToObject(root, "measurements", measurements);
    publish_json(g_telemetry_topic, root);
    cJSON_Delete(root);
}

void publish_edge_inference(const char *measurement_name, double input_value, double score,
                            bool is_anomaly, const std::string &timestamp) {
    cJSON *root = cJSON_CreateObject();
    cJSON_AddStringToObject(root, "device_id", CONFIG_EAI_DEVICE_ID);
    cJSON_AddStringToObject(root, "measurement_name", measurement_name);
    cJSON_AddNumberToObject(root, "input_value", input_value);
    cJSON_AddNumberToObject(root, "score", score);
    cJSON_AddItemToObject(root, "is_anomaly", cJSON_CreateBool(is_anomaly ? 1 : 0));
    cJSON_AddStringToObject(root, "inference_location", "edge");
    cJSON_AddStringToObject(root, "timestamp", timestamp.c_str());
    publish_json(g_inference_topic, root);
    cJSON_Delete(root);
}

bool topic_matches(const char *topic, int topic_len, const std::string &expected) {
    return topic != nullptr && topic_len == static_cast<int>(expected.size()) &&
           memcmp(topic, expected.data(), expected.size()) == 0;
}

void handle_command(const char *data, int data_len) {
    cJSON *root = cJSON_ParseWithLength(data, static_cast<size_t>(data_len));
    if (root == nullptr) {
        ESP_LOGW(TAG, "Ignoring malformed command payload");
        return;
    }
    const cJSON *name_item = cJSON_GetObjectItemCaseSensitive(root, "name");
    const cJSON *params = cJSON_GetObjectItemCaseSensitive(root, "params");
    if (!cJSON_IsString(name_item) || !cJSON_IsObject(params)) {
        ESP_LOGW(TAG, "Ignoring command with missing name or params");
        cJSON_Delete(root);
        return;
    }
    const char *name = name_item->valuestring;
    if (strcmp(name, "set_interval") == 0) {
        const cJSON *interval = cJSON_GetObjectItemCaseSensitive(params, "interval_ms");
        if (cJSON_IsNumber(interval) && interval->valueint >= 100 && interval->valueint <= 60000) {
            g_interval_ms = interval->valueint;
            ESP_LOGI(TAG, "set_interval -> %d ms", g_interval_ms);
        } else {
            ESP_LOGW(TAG, "Ignoring set_interval with invalid params");
        }
    } else if (strcmp(name, "set_edge_inference") == 0) {
        const cJSON *enabled = cJSON_GetObjectItemCaseSensitive(params, "enabled");
        if (cJSON_IsBool(enabled)) {
            g_edge_inference_enabled = cJSON_IsTrue(enabled);
            ESP_LOGI(TAG, "set_edge_inference -> %s", g_edge_inference_enabled ? "true" : "false");
        } else {
            ESP_LOGW(TAG, "Ignoring set_edge_inference with invalid params");
        }
    } else {
        ESP_LOGI(TAG, "Ignoring unsupported command '%s'", name);
    }
    cJSON_Delete(root);
}

void mqtt_event_handler(void *arg, esp_event_base_t base, int32_t event_id, void *event_data) {
    (void)arg;
    (void)base;
    auto *event = static_cast<esp_mqtt_event_handle_t>(event_data);
    switch (static_cast<esp_mqtt_event_id_t>(event_id)) {
        case MQTT_EVENT_CONNECTED:
            g_mqtt_connected = true;
            ESP_LOGI(TAG, "MQTT connected");
            esp_mqtt_client_subscribe(g_mqtt_client, g_commands_topic.c_str(), 1);
            publish_status("online");
            break;
        case MQTT_EVENT_DISCONNECTED:
            g_mqtt_connected = false;
            ESP_LOGW(TAG, "MQTT disconnected");
            break;
        case MQTT_EVENT_DATA:
            if (topic_matches(event->topic, event->topic_len, g_commands_topic)) {
                handle_command(event->data, event->data_len);
            }
            break;
        default:
            break;
    }
}

void start_mqtt() {
    g_status_topic = std::string("eai/devices/") + CONFIG_EAI_DEVICE_ID + "/status";
    g_telemetry_topic = std::string("eai/devices/") + CONFIG_EAI_DEVICE_ID + "/telemetry";
    g_inference_topic = std::string("eai/devices/") + CONFIG_EAI_DEVICE_ID + "/inference";
    g_commands_topic = std::string("eai/devices/") + CONFIG_EAI_DEVICE_ID + "/commands";

    snprintf(g_last_will_payload, sizeof(g_last_will_payload),
             "{\"device_id\":\"%s\",\"status\":\"offline\",\"timestamp\":\"%s\"}",
             CONFIG_EAI_DEVICE_ID, iso8601_now().c_str());

    esp_mqtt_client_config_t cfg = {};
    cfg.broker.address.uri = CONFIG_EAI_MQTT_URI;
    cfg.credentials.client_id = CONFIG_EAI_DEVICE_ID;
    cfg.credentials.username = CONFIG_EAI_DEVICE_ID;
    cfg.credentials.authentication.password = CONFIG_EAI_MQTT_PASSWORD;
    cfg.session.keepalive = 30;
    cfg.session.protocol_ver = MQTT_PROTOCOL_V_3_1_1;
    cfg.session.last_will.topic = g_status_topic.c_str();
    cfg.session.last_will.msg = g_last_will_payload;
    cfg.session.last_will.msg_len = static_cast<int>(strlen(g_last_will_payload));
    cfg.session.last_will.qos = 1;
    cfg.session.last_will.retain = 1;

    g_mqtt_client = esp_mqtt_client_init(&cfg);
    esp_mqtt_client_register_event(g_mqtt_client, ESP_EVENT_ANY_ID, mqtt_event_handler, nullptr);
    esp_mqtt_client_start(g_mqtt_client);
}

}  // namespace

extern "C" void app_main(void) {
    esp_err_t ret = nvs_flash_init();
    if (ret == ESP_ERR_NVS_NO_FREE_PAGES || ret == ESP_ERR_NVS_NEW_VERSION_FOUND) {
        ESP_ERROR_CHECK(nvs_flash_erase());
        ret = nvs_flash_init();
    }
    ESP_ERROR_CHECK(ret);

    connect_wifi();
    sync_time();
    start_mqtt();

    ZScoreDetector temperature_detector(ANOMALY_THRESHOLD, ANOMALY_WARMUP, ANOMALY_WINDOW);
    ZScoreDetector humidity_detector(ANOMALY_THRESHOLD, ANOMALY_WARMUP, ANOMALY_WINDOW);

    int64_t last_publish_us = 0;
    while (true) {
        const int64_t now_us = esp_timer_get_time();
        const int64_t interval_us = static_cast<int64_t>(g_interval_ms) * 1000;
        if (g_mqtt_connected && now_us - last_publish_us >= interval_us) {
            last_publish_us = now_us;
            const double temperature =
                23.5 + (static_cast<double>(esp_random() % 1000) / 1000.0) - 0.5;
            const double humidity =
                45.0 + (static_cast<double>(esp_random() % 2000) / 1000.0) - 1.0;
            const std::string timestamp = iso8601_now();

            publish_telemetry(temperature, humidity, timestamp);

            if (g_edge_inference_enabled) {
                const auto temp_result = temperature_detector.update(temperature);
                publish_edge_inference("temperature", temperature, temp_result.first,
                                       temp_result.second, timestamp);
                const auto hum_result = humidity_detector.update(humidity);
                publish_edge_inference("humidity", humidity, hum_result.first,
                                       hum_result.second, timestamp);
                if (temp_result.second) {
                    ESP_LOGW(TAG, "Edge anomaly: temperature score %.2f", temp_result.first);
                }
            }
        }
        vTaskDelay(pdMS_TO_TICKS(50));
    }
}
