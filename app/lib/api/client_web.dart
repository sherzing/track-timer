import 'package:http/browser_client.dart';
import 'package:http/http.dart' as http;

/// Browser client that sends the `tt_session` cookie.
http.Client createHttpClient() => BrowserClient()..withCredentials = true;
