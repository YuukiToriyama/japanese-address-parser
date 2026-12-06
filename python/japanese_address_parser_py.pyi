from os import PathLike
from typing import TypedDict


class _Point(TypedDict):
    lat: float
    lng: float
    level: int


class _RequiredNormalized(TypedDict):
    other: str
    level: int
    metadata: dict[str, object]


class _NormalizedAddress(_RequiredNormalized, total=False):
    pref: str
    city: str
    town: str
    addr: str
    point: _Point


class ParseResult:
    """
    A class represent parse result.

    パース処理の結果を表すクラスです。
    """

    normalized: _NormalizedAddress | None
    level: int | None
    point: _Point | None
    address: dict[str, str]
    """
    都道府県名、市区町村名、町名、それ以降の文字列をそれぞれ格納する辞書型を返します。
    
    {prefecture: str, city: str, town: str, rest: str}
    """

    error: dict[str, str]
    """
    パース処理中にエラーが発生した場合、エラーのタイプとエラーメッセージを格納する辞書型を返します。
    
    {error_type: str, error_message: str}
    """


def parse(address: str) -> ParseResult:
    """
    Format informal address into formal style

    入力された住所を正式な表記に整形します。

    :param address: 住所
    :return: ParseResult
    """


async def parse_async(address: str) -> ParseResult:
    """
    Format informal address into formal style (async)

    入力された住所を正式な表記に整形します（非同期版）。

    :param address: 住所
    :return: ParseResult
    """


class V2Parser:
    def parse(self, address: str, level: int = 8) -> ParseResult: ...
    def normalize(self, address: str, level: int = 8) -> _NormalizedAddress: ...
    async def parse_async(self, address: str, level: int = 8) -> ParseResult: ...


LocalParser = V2Parser


class Parser:
    @staticmethod
    def from_v2_directory(path: str | PathLike[str]) -> V2Parser: ...
    @staticmethod
    def from_v2_url(url: str = ...) -> V2Parser: ...

    def __new__(cls) -> Parser:
        """
        Construct a parser.
    
        パーサーを生成します。

        :return: JapaneseAddressParser
        """

    def parse(self, address: str) -> ParseResult:
        """
        Format informal address into formal style

        入力された住所を正式な表記に整形します。

        :param address: 住所
        :return: ParseResult
        """

    async def parse_async(self, address: str) -> ParseResult:
        """
        Format informal address into formal style (async)

        入力された住所を正式な表記に整形します（非同期版）。

        :param address: 住所
        :return: ParseResult
        """
