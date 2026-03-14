# Historian API Integration Guide

A comprehensive API reference for IoT platforms integrating with the Historian time-series database system.

## Table of Contents

1. [Overview](#overview)
2. [Base URL & Configuration](#base-url--configuration)
3. [Authentication](#authentication)
4. [Dashboard APIs](#dashboard-apis)
5. [Field Sites APIs](#field-sites-apis)
6. [Tags APIs](#tags-apis)
7. [Storage APIs](#storage-apis)
8. [Security APIs](#security-apis)
9. [WebSocket (Real-time)](#websocket-real-time)
10. [Integration Examples](#integration-examples)
11. [Error Handling](#error-handling)
12. [Rate Limiting](#rate-limiting)

---

## Overview

The Historian API provides a RESTful interface for monitoring industrial IoT data, managing field sites, and analyzing time-series data.

### Base URL

```
http://localhost:8080
```

### Content Type

All requests and responses use JSON:

```
Content-Type: application/json
```

---

## Base URL & Configuration

### Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `HISTORIAN_SERVER_HOST` | `0.0.0.0` | Server bind address |
| `HISTORIAN_SERVER_PORT` | `8080` | Server port |
| `HISTORIAN_PROMETHEUS_URL` | `http://localhost:9090` | Prometheus backend |
| `HISTORIAN_ALERTMANAGER_URL` | `http://localhost:9093` | Alertmanager backend |

### Health Check

Verify the server is running:

```bash
curl http://localhost:8080/health
```

**Response:** `OK`

---

## Authentication

### OAuth2/OIDC Flow

The API uses OAuth2 with OIDC for authentication. Users are redirected to an identity provider for login.

### Authentication Endpoints

| Method | Endpoint | Description |
|--------|----------|-------------|
| GET | `/api/auth/login` | Redirect to OIDC provider |
| GET | `/api/auth/callback` | Handle OIDC callback |
| GET | `/api/auth/session` | Get current session |
| POST | `/api/auth/logout` | Logout and clear tokens |

### Login Flow

```typescript
// 1. Redirect user to login
const login = () => {
  window.location.href = 'http://localhost:8080/api/auth/login';
};

// 2. After OIDC callback, check session
const checkSession = async () => {
  const response = await fetch('http://localhost:8080/api/auth/session', {
    credentials: 'include'
  });
  const data = await response.json();
  return data.user;
};

// 3. Logout
const logout = async () => {
  await fetch('http://localhost:8080/api/auth/logout', {
    method: 'POST',
    credentials: 'include'
  });
};
```

### Session Response

```json
{
  "user": {
    "id": "user-123",
    "email": "operator@company.com",
    "name": "John Operator",
    "role": "admin"
  },
  "expires_at": "2024-01-15T10:30:00Z"
}
```

### Cookie Configuration

- **Access Token**: `HttpOnly; Secure; SameSite=Strict; Path=/api`
- **Refresh Token**: `HttpOnly; Secure; SameSite=Lax; Path=/`

---

## Dashboard APIs

### 1. Get System Status

**GET** `/api/dashboard/status`

Returns overall system health status.

**Response:**

```json
{
  "status": "GREEN",
  "last_updated": "2024-01-15T10:30:00Z",
  "active_problem_count": 2
}
```

| Field | Type | Description |
|-------|------|-------------|
| `status` | string | `GREEN`, `AMBER`, or `RED` |
| `last_updated` | datetime | Last status update time |
| `active_problem_count` | integer | Number of active problems |

### 2. Get Dashboard Summary

**GET** `/api/dashboard/summary`

Returns 6 summary metrics in a single request.

**Response:**

```json
{
  "data_rate": {
    "current": 850000,
    "baseline": 1000000,
    "percent_of_normal": 85.0,
    "mqtt_rate": 340000,
    "opcua_rate": 297500,
    "modbus_rate": 212500
  },
  "dropped_data": {
    "count": 1500,
    "last_5min": 12
  },
  "field_sites": {
    "connected": 45,
    "total": 50,
    "disconnected_over_5min": 3
  },
  "active_alerts": {
    "critical": 1,
    "warning": 3
  },
  "recording_delay": {
    "seconds": 0.5
  },
  "days_until_full": {
    "hot": 5,
    "warm": 20,
    "cold": 180
  }
}
```

### 3. Get Active Problems

**GET** `/api/dashboard/problems`

Returns list of active problems/alerts.

**Response:**

```json
[
  {
    "severity": "critical",
    "message": "Site-003 buffer at 95% capacity",
    "source": "buffer_high",
    "timestamp": "2024-01-15T10:25:00Z"
  },
  {
    "severity": "warning",
    "message": "High latency detected on Plant B",
    "source": "latency_threshold",
    "timestamp": "2024-01-15T10:20:00Z"
  }
]
```

### 4. Get Data Rate Chart

**GET** `/api/dashboard/charts/data-rate`

Returns timeseries data for data rate visualization.

**Response:**

```json
{
  "points": [
    {
      "timestamp": "2024-01-15T10:00:00Z",
      "value": 850000
    },
    {
      "timestamp": "2024-01-15T10:05:00Z",
      "value": 875000
    }
  ]
}
```

### 5. Get Recording Speed Chart

**GET** `/api/dashboard/charts/recording-speed`

Returns recording latency timeseries.

**Response:**

```json
{
  "points": [
    {
      "timestamp": "2024-01-15T10:00:00Z",
      "value": 0.5
    },
    {
      "timestamp": "2024-01-15T10:05:00Z",
      "value": 0.6
    }
  ]
}
```

---

## Field Sites APIs

### 1. List All Sites

**GET** `/api/sites`

Returns all field sites with connection status.

**Response:**

```json
[
  {
    "id": "site-001",
    "name": "Plant A - Main",
    "status": "connected",
    "buffer_used": 45.5,
    "buffered_readings": 1500000,
    "waiting_since": null,
    "last_seen": "2024-01-15T10:30:00Z"
  },
  {
    "id": "site-002",
    "name": "Plant B - Secondary",
    "status": "disconnected",
    "buffer_used": 95.0,
    "buffered_readings": 5200000,
    "waiting_since": "2024-01-15T10:00:00Z",
    "last_seen": "2024-01-15T09:30:00Z"
  }
]
```

### 2. Get Site Detail

**GET** `/api/sites/:id`

Returns detailed information for a specific site.

**Parameters:**
- `id` (path): Site identifier

**Response:**

```json
{
  "id": "site-001",
  "name": "Plant A - Main",
  "status": "connected",
  "buffer_used": 45.5,
  "buffered_readings": 1500000,
  "waiting_since": null,
  "last_seen": "2024-01-15T10:30:00Z"
}
```

### 3. Get Buffer History

**GET** `/api/sites/:id/buffer`

Returns 24-hour buffer fill history.

**Parameters:**
- `id` (path): Site identifier

**Response:**

```json
{
  "site_id": "site-001",
  "readings": [
    {
      "timestamp": "2024-01-15T10:00:00Z",
      "fill_percent": 45.5
    },
    {
      "timestamp": "2024-01-15T09:00:00Z",
      "fill_percent": 42.0
    }
  ]
}
```

### 4. Get Connectivity History

**GET** `/api/sites/:id/connectivity`

Returns 7-day connectivity statistics.

**Parameters:**
- `id` (path): Site identifier

**Response:**

```json
{
  "site_id": "site-001",
  "days": [
    {
      "date": "2024-01-15",
      "connected_minutes": 1380,
      "disconnected_minutes": 60
    },
    {
      "date": "2024-01-14",
      "connected_minutes": 1440,
      "disconnected_minutes": 0
    }
  ]
}
```

---

## Tags APIs

### 1. List Tags

**GET** `/api/tags`

Returns paginated list of tags.

**Query Parameters:**

| Parameter | Default | Description |
|-----------|---------|-------------|
| `page` | 1 | Page number |
| `page_size` | 50 | Items per page (max 100) |

**Response:**

```json
{
  "tags": [
    {
      "id": "tag-0001",
      "name": "Temperature_001",
      "current_value": "25.5",
      "unit": "°C",
      "quality": "good",
      "last_updated": "2024-01-15T10:30:00Z",
      "tag_type": "analogue",
      "safety_critical": true,
      "path": "/PlantA/Area1/Line1"
    }
  ],
  "pagination": {
    "page": 1,
    "page_size": 50,
    "total_items": 1000,
    "total_pages": 20
  }
}
```

### 2. Get Tag Detail

**GET** `/api/tags/:id`

Returns detailed information for a specific tag.

**Parameters:**
- `id` (path): Tag identifier

**Response:**

```json
{
  "id": "tag-0001",
  "name": "Temperature_Sensor_001",
  "current_value": "25.5",
  "unit": "°C",
  "quality": "good",
  "last_updated": "2024-01-15T10:30:00Z",
  "tag_type": "analogue",
  "safety_critical": true,
  "path": "/PlantA/Area1/Line1/Temperature_Sensor_001"
}
```

### 3. Search Tags

**GET** `/api/tags/search?q=<query>`

Search tags by name. **SLA: <300ms**

**Query Parameters:**

| Parameter | Description |
|-----------|-------------|
| `q` | Search query (required, min 2 chars) |

**Response:**

```json
[
  {
    "id": "tag-0001",
    "name": "Temperature_001",
    "current_value": "25.5",
    "unit": "°C",
    "quality": "good",
    "last_updated": "2024-01-15T10:30:00Z",
    "tag_type": "analogue",
    "safety_critical": true,
    "path": "/PlantA/Area1/Line1"
  }
]
```

### 4. Get Tag Tree

**GET** `/api/tags/tree`

Returns plant hierarchy as a tree structure.

**Response:**

```json
{
  "id": "root",
  "name": "All Plants",
  "node_type": "site",
  "quality": "good",
  "children": [
    {
      "id": "plant-a",
      "name": "Plant A",
      "node_type": "area",
      "quality": "good",
      "children": [
        {
          "id": "area-1",
          "name": "Area 1",
          "node_type": "area",
          "quality": "good",
          "children": [
            {
              "id": "tag-001",
              "name": "Temperature_001",
              "node_type": "tag",
              "quality": "good",
              "children": []
            }
          ]
        }
      ]
    }
  ]
}
```

### 5. Get Latest Values

**GET** `/api/tags/latest`

Returns latest values for all tags.

**Response:**

```json
[
  {
    "id": "tag-0001",
    "name": "Tag_0001",
    "current_value": "12.3",
    "unit": null,
    "quality": "good",
    "last_updated": "2024-01-15T10:30:00Z",
    "tag_type": "analogue",
    "safety_critical": false,
    "path": "/PlantA"
  }
]
```

---

## Storage APIs

### 1. Get Storage Tiers

**GET** `/api/storage/tiers`

Returns Hot/Warm/Cold storage capacity.

**Response:**

```json
{
  "hot": {
    "name": "Hot",
    "used_bytes": 500000000000,
    "total_bytes": 1000000000000,
    "percent_used": 50.0,
    "days_remaining": 5
  },
  "warm": {
    "name": "Warm",
    "used_bytes": 2000000000000,
    "total_bytes": 10000000000000,
    "percent_used": 20.0,
    "days_remaining": 20
  },
  "cold": {
    "name": "Cold",
    "used_bytes": 10000000000000,
    "total_bytes": 100000000000000,
    "percent_used": 10.0,
    "days_remaining": 180
  }
}
```

### 2. Get Archive Status

**GET** `/api/storage/archive`

Returns archive job status.

**Response:**

```json
{
  "state": "running",
  "count": 15000,
  "started_at": "2024-01-15T08:00:00Z",
  "elapsed_minutes": 150
}
```

### 3. Get Storage Cost

**GET** `/api/storage/cost`

Returns storage cost estimates. **Requires operator+ role.**

**Response:**

```json
[
  {
    "tier": "Hot",
    "used_gb": 500.0,
    "rate_per_gb": 0.50,
    "monthly_cost": 250.0
  },
  {
    "tier": "Warm",
    "used_gb": 2000.0,
    "rate_per_gb": 0.25,
    "monthly_cost": 500.0
  },
  {
    "tier": "Cold",
    "used_gb": 10000.0,
    "rate_per_gb": 0.05,
    "monthly_cost": 500.0
  }
]
```

---

## Security APIs

### 1. Get Login Activity

**GET** `/api/security/logins`

Returns login activity for last 24 hours. **Requires admin role.**

**Response:**

```json
[
  {
    "timestamp": "2024-01-15T10:30:00Z",
    "user": "admin@example.com",
    "auth_method": "OIDC",
    "success": true
  }
]
```

### 2. Get Certificate Status

**GET** `/api/security/certs`

Returns certificate expiry information. **Requires admin role.**

**Response:**

```json
[
  {
    "name": "Server TLS",
    "expires_at": "2025-01-15T00:00:00Z",
    "days_remaining": 365
  }
]
```

### 3. Get Audit Log

**GET** `/api/security/audit`

Returns audit log entries. **Requires admin role.**

**Response:**

```json
[
  {
    "timestamp": "2024-01-15T10:30:00Z",
    "user": "admin@example.com",
    "action": "admin",
    "resource": "settings",
    "details": "Updated storage thresholds"
  }
]
```

---

## WebSocket (Real-time)

For real-time updates, implement Server-Sent Events (SSE):

```typescript
// Subscribe to real-time events
const eventSource = new EventSource(
  'http://localhost:8080/api/events/stream',
  { withCredentials: true }
);

eventSource.onmessage = (event) => {
  const data = JSON.parse(event.data);

  switch (data.type) {
    case 'tag_update':
      console.log('Tag updated:', data.payload);
      break;
    case 'alert':
      console.log('New alert:', data.payload);
      break;
    case 'site_status':
      console.log('Site status changed:', data.payload);
      break;
  }
};

eventSource.onerror = (error) => {
  console.error('SSE error:', error);
};
```

### Event Types

| Event | Description |
|-------|-------------|
| `tag_update` | Tag value changed |
| `alert` | New alert triggered |
| `site_status` | Site connection status changed |
| `buffer_alert` | Buffer threshold exceeded |

---

## Integration Examples

### Python Integration

```python
import requests
import json

BASE_URL = "http://localhost:8080"

class HistorianClient:
    def __init__(self, base_url=BASE_URL):
        self.base_url = base_url
        self.session = requests.Session()
        self.session.cookies = requests.cookies.RequestsCookieJar()

    def login(self):
        """Redirect to login, then call callback with auth code"""
        response = self.session.get(f"{self.base_url}/api/auth/session")
        return response.json()

    def get_dashboard_status(self):
        response = self.session.get(f"{self.base_url}/api/dashboard/status")
        return response.json()

    def get_sites(self):
        response = self.session.get(f"{self.base_url}/api/sites")
        return response.json()

    def get_site(self, site_id):
        response = self.session.get(f"{self.base_url}/api/sites/{site_id}")
        return response.json()

    def get_tags(self, page=1, page_size=50):
        response = self.session.get(
            f"{self.base_url}/api/tags",
            params={"page": page, "page_size": page_size}
        )
        return response.json()

    def search_tags(self, query):
        response = self.session.get(
            f"{self.base_url}/api/tags/search",
            params={"q": query}
        )
        return response.json()

    def get_storage_tiers(self):
        response = self.session.get(f"{self.base_url}/api/storage/tiers")
        return response.json()

# Usage
client = HistorianClient()
status = client.get_dashboard_status()
print(f"System status: {status['status']}")

sites = client.get_sites()
for site in sites:
    print(f"{site['name']}: {site['status']}")

tags = client.search_tags("temperature")
print(f"Found {len(tags)} temperature tags")
```

### Node.js Integration

```javascript
const axios = require('axios');

class HistorianClient {
  constructor(baseUrl = 'http://localhost:8080') {
    this.client = axios.create({
      baseURL: baseUrl,
      withCredentials: true,
      timeout: 30000,
    });
  }

  async login() {
    // Redirect to OIDC login
    window.location.href = `${this.client.defaults.baseURL}/api/auth/login`;
  }

  async getSession() {
    const { data } = await this.client.get('/api/auth/session');
    return data;
  }

  async getDashboardStatus() {
    const { data } = await this.client.get('/api/dashboard/status');
    return data;
  }

  async getDashboardSummary() {
    const { data } = await this.client.get('/api/dashboard/summary');
    return data;
  }

  async getSites() {
    const { data } = await this.client.get('/api/sites');
    return data;
  }

  async getSite(siteId) {
    const { data } = await this.client.get(`/api/sites/${siteId}`);
    return data;
  }

  async getSiteBuffer(siteId) {
    const { data } = await this.client.get(`/api/sites/${siteId}/buffer`);
    return data;
  }

  async getSiteConnectivity(siteId) {
    const { data } = await this.client.get(`/api/sites/${siteId}/connectivity`);
    return data;
  }

  async getTags(page = 1, pageSize = 50) {
    const { data } = await this.client.get('/api/tags', {
      params: { page, page_size: pageSize }
    });
    return data;
  }

  async getTag(tagId) {
    const { data } = await this.client.get(`/api/tags/${tagId}`);
    return data;
  }

  async searchTags(query) {
    const { data } = await this.client.get('/api/tags/search', {
      params: { q: query }
    });
    return data;
  }

  async getTagTree() {
    const { data } = await this.client.get('/api/tags/tree');
    return data;
  }

  async getLatestTags() {
    const { data } = await this.client.get('/api/tags/latest');
    return data;
  }

  async getStorageTiers() {
    const { data } = await this.client.get('/api/storage/tiers');
    return data;
  }

  async getStorageCost() {
    const { data } = await this.client.get('/api/storage/cost');
    return data;
  }
}

module.exports = HistorianClient;
```

### C#/.NET Integration

```csharp
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text.Json;

public class HistorianClient : IDisposable
{
    private readonly HttpClient _httpClient;
    private readonly CookieContainer _cookies = new();

    public HistorianClient(string baseUrl = "http://localhost:8080")
    {
        var handler = new HttpClientHandler { CookieContainer = _cookies };
        _httpClient = new HttpClient(handler)
        {
            BaseAddress = new Uri(baseUrl)
        };
        _httpClient.DefaultRequestHeaders.Accept.Add(
            new MediaTypeWithQualityHeaderValue("application/json"));
    }

    public async Task<DashboardStatus> GetDashboardStatusAsync()
    {
        var response = await _httpClient.GetAsync("/api/dashboard/status");
        return await DeserializeAsync<DashboardStatus>(response);
    }

    public async Task<List<FieldSite>> GetSitesAsync()
    {
        var response = await _httpClient.GetAsync("/api/sites");
        return await DeserializeAsync<List<FieldSite>>(response);
    }

    public async Task<FieldSite> GetSiteAsync(string siteId)
    {
        var response = await _httpClient.GetAsync($"/api/sites/{siteId}");
        return await DeserializeAsync<FieldSite>(response);
    }

    public async Task<TagListResponse> GetTagsAsync(int page = 1, int pageSize = 50)
    {
        var response = await _httpClient.GetAsync(
            $"/api/tags?page={page}&page_size={pageSize}");
        return await DeserializeAsync<TagListResponse>(response);
    }

    public async Task<List<Tag>> SearchTagsAsync(string query)
    {
        var response = await _httpClient.GetAsync(
            $"/api/tags/search?q={Uri.EscapeDataString(query)}");
        return await DeserializeAsync<List<Tag>>(response);
    }

    public async Task<StorageTiers> GetStorageTiersAsync()
    {
        var response = await _httpClient.GetAsync("/api/storage/tiers");
        return await DeserializeAsync<StorageTiers>(response);
    }

    private async Task<T> DeserializeAsync<T>(HttpResponseMessage response)
    {
        var json = await response.Content.ReadAsStringAsync();
        return JsonSerializer.Deserialize<T>(json, new JsonSerializerOptions
        {
            PropertyNameCaseInsensitive = true
        });
    }

    public void Dispose()
    {
        _httpClient.Dispose();
    }
}

// Data Models
public record DashboardStatus(string Status, DateTime LastUpdated, int ActiveProblemCount);
public record FieldSite(string Id, string Name, string Status, double BufferUsed,
    long BufferedReadings, DateTime? LastSeen);
public record TagListResponse(List<Tag> Tags, Pagination Pagination);
public record Tag(string Id, string Name, string CurrentValue, string Quality,
    DateTime LastUpdated);
public record Pagination(int Page, int PageSize, long TotalItems, int TotalPages);
public record StorageTiers(StorageTier Hot, StorageTier Warm, StorageTier Cold);
public record StorageTier(string Name, long UsedBytes, long TotalBytes,
    double PercentUsed, int DaysRemaining);
```

### Go Integration

```go
package historian

import (
    "encoding/json"
    "net/http"
    "net/url"
)

type Client struct {
    BaseURL string
    Client  *http.Client
}

func NewClient(baseURL string) *Client {
    return &Client{
        BaseURL: baseURL,
        Client:  &http.Client{},
    }
}

type DashboardStatus struct {
    Status              string `json:"status"`
    LastUpdated         string `json:"last_updated"`
    ActiveProblemCount  int    `json:"active_problem_count"`
}

type FieldSite struct {
    ID                string  `json:"id"`
    Name              string  `json:"name"`
    Status            string  `json:"status"`
    BufferUsed        float64 `json:"buffer_used"`
    BufferedReadings  int64   `json:"buffered_readings"`
    LastSeen          string  `json:"last_seen"`
}

type Tag struct {
    ID            string `json:"id"`
    Name          string `json:"name"`
    CurrentValue  string `json:"current_value"`
    Quality       string `json:"quality"`
    LastUpdated   string `json:"last_updated"`
    TagType       string `json:"tag_type"`
}

func (c *Client) GetDashboardStatus() (*DashboardStatus, error) {
    resp, err := c.Client.Get(c.BaseURL + "/api/dashboard/status")
    if err != nil {
        return nil, err
    }
    defer resp.Body.Close()

    var status DashboardStatus
    if err := json.NewDecoder(resp.Body).Decode(&status); err != nil {
        return nil, err
    }
    return &status, nil
}

func (c *Client) GetSites() ([]FieldSite, error) {
    resp, err := c.Client.Get(c.BaseURL + "/api/sites")
    if err != nil {
        return nil, err
    }
    defer resp.Body.Close()

    var sites []FieldSite
    if err := json.NewDecoder(resp.Body).Decode(&sites); err != nil {
        return nil, err
    }
    return sites, nil
}

func (c *Client) SearchTags(query string) ([]Tag, error) {
    resp, err := c.Client.Get(c.BaseURL + "/api/tags/search?q=" + url.QueryEscape(query))
    if err != nil {
        return nil, err
    }
    defer resp.Body.Close()

    var tags []Tag
    if err := json.NewDecoder(resp.Body).Decode(&tags); err != nil {
        return nil, err
    }
    return tags, nil
}
```

---

## Error Handling

### Error Response Format

```json
{
  "error": "Not Found",
  "details": "The requested site was not found"
}
```

### HTTP Status Codes

| Code | Meaning |
|------|---------|
| 200 | Success |
| 400 | Bad Request |
| 401 | Unauthorized |
| 403 | Forbidden |
| 404 | Not Found |
| 429 | Too Many Requests |
| 500 | Internal Server Error |
| 503 | Service Unavailable |

### Error Types

```typescript
interface ApiError {
  error: string;      // Error type
  details: string;    // Detailed message
}
```

### Handling Errors

```typescript
async function fetchWithErrorHandling(url: string) {
  try {
    const response = await fetch(url, { credentials: 'include' });

    if (!response.ok) {
      const error = await response.json();

      switch (response.status) {
        case 401:
          // Redirect to login
          window.location.href = '/login';
          break;
        case 403:
          console.error('Access denied:', error.details);
          break;
        case 429:
          console.error('Rate limited, retry after:', error.details);
          break;
        default:
          console.error('API error:', error);
      }
      throw error;
    }

    return await response.json();
  } catch (err) {
    if (err instanceof TypeError) {
      console.error('Network error:', err.message);
    }
    throw err;
  }
}
```

---

## Rate Limiting

### Limits

| Endpoint | Limit |
|----------|-------|
| `/api/tags/search` | 60 requests/minute |
| General endpoints | 120 requests/minute |

### Headers

```
X-RateLimit-Limit: 60
X-RateLimit-Remaining: 45
X-RateLimit-Reset: 1705312800
```

### Handling Rate Limits

```typescript
async function rateLimitedFetch(url: string, retries = 3) {
  for (let i = 0; i < retries; i++) {
    const response = await fetch(url);

    if (response.status === 429) {
      const resetTime = response.headers.get('X-RateLimit-Reset');
      const waitTime = resetTime ? (parseInt(resetTime) * 1000) - Date.now() : 60000;
      await new Promise(resolve => setTimeout(resolve, waitTime));
      continue;
    }

    return response;
  }
  throw new Error('Rate limit exceeded');
}
```

---

## Data Models Reference

### Dashboard Status

```typescript
type Status = 'GREEN' | 'AMBER' | 'RED';

interface DashboardStatusResponse {
  status: Status;
  last_updated: string;  // ISO 8601
  active_problem_count: number;
}
```

### Field Site

```typescript
interface FieldSite {
  id: string;
  name: string;
  status: 'connected' | 'disconnected';
  buffer_used: number;      // Percentage 0-100
  buffered_readings: number;
  waiting_since: string | null;  // ISO 8601
  last_seen: string;        // ISO 8601
}
```

### Tag

```typescript
interface Tag {
  id: string;
  name: string;
  current_value: string;
  unit: string | null;
  quality: 'good' | 'bad' | 'uncertain';
  last_updated: string;  // ISO 8601
  tag_type: 'analogue' | 'digital' | 'string';
  safety_critical: boolean;
  path: string;  // Plant hierarchy path
}
```

### Storage Tier

```typescript
interface StorageTier {
  name: string;
  used_bytes: number;
  total_bytes: number;
  percent_used: number;
  days_remaining: number;
}
```

---

## Best Practices

### 1. Use Pagination

```typescript
// Always use pagination for large datasets
const getAllTags = async () => {
  const allTags = [];
  let page = 1;
  let hasMore = true;

  while (hasMore) {
    const { tags, pagination } = await client.getTags(page);
    allTags.push(...tags);
    hasMore = page < pagination.total_pages;
    page++;
  }

  return allTags;
};
```

### 2. Cache Responsibly

```typescript
// Cache dashboard summary for 30 seconds
const getCachedDashboard = useMemo(() => {
  return cachedDashboard || fetchDashboard();
}, [cachedDashboard]);

// Use React Query for automatic caching
const { data } = useQuery({
  queryKey: ['dashboard', 'summary'],
  queryFn: fetchDashboardSummary,
  staleTime: 30000, // 30 seconds
});
```

### 3. Handle Offline Gracefully

```typescript
window.addEventListener('offline', () => {
  console.log('Network offline');
  // Show offline indicator
});

window.addEventListener('online', () => {
  console.log('Network online');
  // Retry failed requests
  retryQueue.retryAll();
});
```

### 4. Batch Requests

```typescript
// Fetch multiple resources in parallel
const [status, summary, sites] = await Promise.all([
  client.getDashboardStatus(),
  client.getDashboardSummary(),
  client.getSites()
]);
```

---

## Support

- **Documentation**: See `/docs` for additional guides
- **Server Guide**: See `server_guide.md` for server setup
- **Client Guide**: See `client_guide_web.md` for React integration
